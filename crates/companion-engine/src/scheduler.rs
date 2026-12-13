use std::sync::Arc;

use tracing::info;

use crate::CompanionEngine;

/// Spawn lightweight idle/blink ticks when monitoring is active (no LLM).
pub fn spawn_idle_animator(engine: Arc<CompanionEngine>) {
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(std::time::Duration::from_secs(12));
        loop {
            tick.tick().await;
            let settings = engine.settings().get();
            if !settings.enabled || settings.reduced_motion {
                continue;
            }
            engine.apply_status(|s| {
                use crate::state::{MarketIntelState, PhysicalAnimState};
                if matches!(
                    s.market_intel,
                    MarketIntelState::Sleeping | MarketIntelState::MarketClosed
                ) {
                    return;
                }
                if matches!(
                    s.physical,
                    PhysicalAnimState::Warning
                        | PhysicalAnimState::Pointing
                        | PhysicalAnimState::Thinking
                        | PhysicalAnimState::Dragged
                ) {
                    return;
                }
                s.physical = match s.physical {
                    PhysicalAnimState::Idle => PhysicalAnimState::Blinking,
                    PhysicalAnimState::Blinking => PhysicalAnimState::LookingAround,
                    PhysicalAnimState::LookingAround => PhysicalAnimState::Idle,
                    other => other,
                };
            });
        }
    });
    info!("Dash idle animator started");
}
