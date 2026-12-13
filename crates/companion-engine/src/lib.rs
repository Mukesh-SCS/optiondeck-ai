//! Dash companion engine — observes research/market events and drives pet intelligence.
//!
//! Does **not** recalculate indicators or compete with the strategy pipeline.
//! Level-1 explanations are deterministic; LLM narration is optional and non-authoritative.

pub mod alerts;
pub mod events;
pub mod memory;
pub mod monitor;
pub mod policies;
pub mod scheduler;
pub mod settings;
pub mod state;

pub use alerts::{CompanionAlert, AlertSeverity};
pub use events::{CompanionBusEvent, CompanionEventKind};
pub use memory::CompanionMemory;
pub use monitor::CompanionMonitor;
pub use settings::CompanionSettings;
pub use state::{
    CompanionSnapshot, CompanionStatus, MarketIntelState, PhysicalAnimState,
};

use std::path::PathBuf;
use std::sync::Arc;

use parking_lot::RwLock;
use tokio::sync::broadcast;

use crate::alerts::AlertStore;
use crate::settings::SharedCompanionSettings;

const BUS_CAP: usize = 128;

#[derive(Clone)]
pub struct CompanionEngine {
    settings: SharedCompanionSettings,
    memory: Arc<RwLock<CompanionMemory>>,
    alerts: Arc<RwLock<AlertStore>>,
    status: Arc<RwLock<CompanionStatus>>,
    tx: broadcast::Sender<CompanionBusEvent>,
    data_dir: PathBuf,
}

impl CompanionEngine {
    pub fn open(data_dir: PathBuf) -> Self {
        let settings_path = data_dir.join("companion_settings.json");
        let memory_path = data_dir.join("companion_memory.json");
        let settings = SharedCompanionSettings::load(&settings_path);
        let memory = CompanionMemory::load(&memory_path);
        let (tx, _) = broadcast::channel(BUS_CAP);
        Self {
            settings,
            memory: Arc::new(RwLock::new(memory)),
            alerts: Arc::new(RwLock::new(AlertStore::default())),
            status: Arc::new(RwLock::new(CompanionStatus::default())),
            tx,
            data_dir,
        }
    }

    pub fn settings(&self) -> SharedCompanionSettings {
        self.settings.clone()
    }

    pub fn subscribe(&self) -> broadcast::Receiver<CompanionBusEvent> {
        self.tx.subscribe()
    }

    pub fn snapshot(&self) -> CompanionSnapshot {
        let settings = self.settings.get();
        let status = self.status.read().clone();
        let alerts = self.alerts.read().recent(32);
        let memory = self.memory.read().clone();
        CompanionSnapshot {
            enabled: settings.enabled,
            pet_name: settings.pet_name.clone(),
            physical: status.physical,
            market_intel: status.market_intel,
            bubble: status.bubble.clone(),
            last_signal_id: status.last_signal_id.clone(),
            last_event_at: status.last_event_at,
            provider_label: status.provider_label.clone(),
            data_quality: status.data_quality.clone(),
            alerts,
            resting_x: memory.resting_x,
            resting_y: memory.resting_y,
            size_scale: settings.pet_size,
            reduced_motion: settings.reduced_motion,
            display_mode: settings.display_mode.clone(),
        }
    }

    pub fn list_alerts(&self, limit: usize) -> Vec<CompanionAlert> {
        self.alerts.read().recent(limit)
    }

    pub fn acknowledge_alert(&self, alert_id: &str) -> bool {
        let mut store = self.alerts.write();
        let ok = store.acknowledge(alert_id);
        if ok {
            let mut mem = self.memory.write();
            mem.dismissed_alert_ids.insert(0, alert_id.to_string());
            mem.dismissed_alert_ids.truncate(200);
            let _ = mem.persist(&self.data_dir.join("companion_memory.json"));
            let _ = self.tx.send(CompanionBusEvent {
                kind: CompanionEventKind::AlertAcknowledged,
                payload: serde_json::json!({ "alert_id": alert_id }),
            });
        }
        ok
    }

    pub fn update_settings(
        &self,
        patch: CompanionSettings,
    ) -> Result<CompanionSettings, String> {
        let next = self.settings.replace(patch)?;
        let _ = self.tx.send(CompanionBusEvent {
            kind: CompanionEventKind::SettingsChanged,
            payload: serde_json::to_value(&next).unwrap_or_default(),
        });
        if !next.enabled {
            self.apply_status(|s| {
                s.physical = PhysicalAnimState::Sleeping;
                s.market_intel = MarketIntelState::Sleeping;
                s.bubble = Some("Dash is offline.".into());
            });
        }
        Ok(next)
    }

    pub fn clear_history(&self) -> Result<(), String> {
        {
            let mut store = self.alerts.write();
            *store = AlertStore::default();
        }
        {
            let mut mem = self.memory.write();
            mem.recent_alert_ids.clear();
            mem.dismissed_alert_ids.clear();
            mem.daily_summaries.clear();
            mem.persist(&self.data_dir.join("companion_memory.json"))
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    pub fn reset_position(&self) -> Result<(), String> {
        let mut mem = self.memory.write();
        mem.resting_x = 0.82;
        mem.resting_y = 0.78;
        mem.persist(&self.data_dir.join("companion_memory.json"))
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn set_position(&self, x: f64, y: f64) {
        let mut mem = self.memory.write();
        mem.resting_x = x.clamp(0.04, 0.96);
        mem.resting_y = y.clamp(0.08, 0.94);
        let _ = mem.persist(&self.data_dir.join("companion_memory.json"));
    }

    pub(crate) fn apply_status<F>(&self, f: F)
    where
        F: FnOnce(&mut CompanionStatus),
    {
        let mut guard = self.status.write();
        f(&mut guard);
        let snap = guard.clone();
        drop(guard);
        let _ = self.tx.send(CompanionBusEvent {
            kind: CompanionEventKind::StateChanged,
            payload: serde_json::to_value(&snap).unwrap_or_default(),
        });
    }

    pub fn emit_alert(&self, alert: CompanionAlert) -> bool {
        let settings = self.settings.get();
        if !settings.enabled {
            return false;
        }
        if !policies::alert_allowed(&settings, &alert) {
            return false;
        }
        let cooldown = if alert.category == "news" {
            settings.alert_cooldown_seconds.max(1800)
        } else { settings.alert_cooldown_seconds };
        let mut store = self.alerts.write();
        if !store.try_insert(alert.clone(), cooldown) {
            return false;
        }
        {
            let mut mem = self.memory.write();
            mem.recent_alert_ids.insert(0, alert.alert_id.clone());
            mem.recent_alert_ids.truncate(100);
            let _ = mem.persist(&self.data_dir.join("companion_memory.json"));
        }
        let _ = self.tx.send(CompanionBusEvent {
            kind: CompanionEventKind::AlertCreated,
            payload: serde_json::to_value(&alert).unwrap_or_default(),
        });
        true
    }

    pub fn publish(&self, kind: CompanionEventKind, payload: serde_json::Value) {
        let _ = self.tx.send(CompanionBusEvent { kind, payload });
    }
}

pub type SharedCompanion = Arc<CompanionEngine>;
