use crate::alerts::{AlertSeverity, CompanionAlert};
use crate::settings::CompanionSettings;

pub fn alert_allowed(settings: &CompanionSettings, alert: &CompanionAlert) -> bool {
    match alert.category.as_str() {
        "call_research" => settings.call_research_alerts,
        "put_research" => settings.put_research_alerts,
        "exit" | "invalidation" => settings.exit_invalidation_alerts,
        "risk" => settings.risk_alerts,
        "news" => settings.news_alerts,
        "economic" => settings.economic_event_alerts,
        "data_quality" | "provider" => true,
        _ => true,
    }
}

/// Map intelligence → preferred physical gesture (visual only).
pub fn physical_for_intel(
    intel: crate::state::MarketIntelState,
    reduced_motion: bool,
) -> crate::state::PhysicalAnimState {
    use crate::state::{MarketIntelState, PhysicalAnimState};
    if reduced_motion {
        return match intel {
            MarketIntelState::Sleeping | MarketIntelState::MarketClosed => {
                PhysicalAnimState::Sleeping
            }
            MarketIntelState::RiskBlocked
            | MarketIntelState::InvalidationWarning
            | MarketIntelState::DataStale
            | MarketIntelState::ProviderOffline => PhysicalAnimState::Warning,
            _ => PhysicalAnimState::Sitting,
        };
    }
    match intel {
        MarketIntelState::MarketMonitoring => PhysicalAnimState::LookingAround,
        MarketIntelState::MarketClosed | MarketIntelState::Sleeping => PhysicalAnimState::Sleeping,
        MarketIntelState::Analyzing => PhysicalAnimState::Thinking,
        MarketIntelState::WatchCall | MarketIntelState::WatchPut => {
            PhysicalAnimState::InspectingChart
        }
        MarketIntelState::ConfirmedResearch => PhysicalAnimState::Pointing,
        MarketIntelState::WaitingForConfirmation => PhysicalAnimState::Idle,
        MarketIntelState::ExitMonitoring => PhysicalAnimState::LookingAround,
        MarketIntelState::InvalidationWarning
        | MarketIntelState::EconomicEventWarning
        | MarketIntelState::RiskBlocked
        | MarketIntelState::DataStale
        | MarketIntelState::ProviderOffline => PhysicalAnimState::Warning,
    }
}

pub fn severity_rank(s: AlertSeverity) -> u8 {
    match s {
        AlertSeverity::Info => 1,
        AlertSeverity::Warning => 2,
        AlertSeverity::Critical => 3,
    }
}
