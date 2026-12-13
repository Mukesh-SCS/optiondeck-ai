//! Bridge research/market buses into the Dash companion engine.

use std::sync::Arc;

use optiondesk_companion_engine::events::{ObservedMarketHealth, ObservedResearchEvent};
use optiondesk_companion_engine::monitor::CompanionMonitor;
use optiondesk_companion_engine::scheduler::spawn_idle_animator;
use optiondesk_companion_engine::{CompanionEngine, SharedCompanion};
use optiondesk_core::{DataState, MarketSession};
use optiondesk_market_data::MarketEvent;
use tracing::info;

use crate::research::SharedResearch;

pub fn spawn_companion_worker(
    companion: SharedCompanion,
    research: SharedResearch,
    mut market_rx: tokio::sync::broadcast::Receiver<MarketEvent>,
) {
    spawn_idle_animator(companion.clone());

    let mut research_rx = research.subscribe();
    tokio::spawn(async move {
        info!("Dash companion worker started");
        loop {
            tokio::select! {
                ev = research_rx.recv() => {
                    match ev {
                        Ok(re) => {
                            let payload = &re.payload;
                            let event_type = payload
                                .get("type")
                                .and_then(|v| v.as_str())
                                .unwrap_or("")
                                .to_string();
                            let observed = ObservedResearchEvent {
                                event_type,
                                signal_id: payload
                                    .get("signal_id")
                                    .and_then(|v| v.as_str())
                                    .map(|s| s.to_string()),
                                from_state: payload
                                    .get("from_state")
                                    .and_then(|v| v.as_str())
                                    .map(|s| s.to_string()),
                                to_state: payload
                                    .get("to_state")
                                    .and_then(|v| v.as_str())
                                    .map(|s| s.to_string()),
                                directional_state: payload
                                    .get("directional_state")
                                    .and_then(|v| v.as_str())
                                    .map(|s| s.to_string()),
                                market_regime: payload
                                    .get("market_regime")
                                    .and_then(|v| v.as_str())
                                    .map(|s| s.to_string()),
                                live_options_ok: payload
                                    .get("live_options_ok")
                                    .and_then(|v| v.as_bool()),
                                risk_reasons: payload
                                    .get("reasons")
                                    .and_then(|v| v.as_array())
                                    .map(|arr| {
                                        arr.iter()
                                            .filter_map(|x| x.as_str().map(|s| s.to_string()))
                                            .collect()
                                    })
                                    .unwrap_or_default(),
                                note: payload
                                    .get("note")
                                    .and_then(|v| v.as_str())
                                    .map(|s| s.to_string()),
                                symbol: payload
                                    .get("symbol")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("SPY")
                                    .to_string(),
                                strategy: payload
                                    .get("strategy")
                                    .and_then(|v| v.as_str())
                                    .map(|s| s.to_string()),
                                data_state: payload
                                    .get("data_state")
                                    .and_then(|v| v.as_str())
                                    .map(|s| s.to_string()),
                                session: payload
                                    .get("session")
                                    .and_then(|v| v.as_str())
                                    .map(|s| s.to_string()),
                            };
                            CompanionMonitor::on_research(&companion, &observed);
                        }
                        Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                        Err(_) => break,
                    }
                }
                ev = market_rx.recv() => {
                    match ev {
                        Ok(MarketEvent::Snapshot(snap)) => {
                            let provider_healthy = !matches!(
                                snap.provenance.state,
                                DataState::Unavailable
                            );
                            let session = match snap.status.session {
                                MarketSession::Closed => "closed",
                                MarketSession::Weekend => "weekend",
                                MarketSession::Holiday => "holiday",
                                MarketSession::PreMarket => "premarket",
                                MarketSession::Regular => "regular",
                                MarketSession::AfterHours => "after_hours",
                                MarketSession::EarlyClose => "early_close",
                                MarketSession::Unknown => "unknown",
                            };
                            CompanionMonitor::on_market_health(
                                &companion,
                                &ObservedMarketHealth {
                                    provider_healthy,
                                    data_state: snap.provenance.state.as_str().to_string(),
                                    session: session.into(),
                                    symbol: snap.symbol.clone(),
                                },
                            );
                        }
                        Ok(MarketEvent::ProviderStatus { healthy, .. }) => {
                            if !healthy {
                                CompanionMonitor::on_market_health(
                                    &companion,
                                    &ObservedMarketHealth {
                                        provider_healthy: false,
                                        data_state: "UNAVAILABLE".into(),
                                        session: "unknown".into(),
                                        symbol: "SPY".into(),
                                    },
                                );
                            }
                        }
                        Ok(MarketEvent::StatusChanged(status)) => {
                            let session = match status.session {
                                MarketSession::Closed => "closed",
                                MarketSession::Weekend => "weekend",
                                MarketSession::Holiday => "holiday",
                                _ => "regular",
                            };
                            CompanionMonitor::on_market_health(
                                &companion,
                                &ObservedMarketHealth {
                                    provider_healthy: true,
                                    data_state: "OK".into(),
                                    session: session.into(),
                                    symbol: status.symbol,
                                },
                            );
                        }
                        Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                        Err(_) => break,
                    }
                }
            }
        }
    });
}

pub fn open_companion(data_dir: &std::path::Path) -> SharedCompanion {
    Arc::new(CompanionEngine::open(data_dir.to_path_buf()))
}
