/** Maps market intel to preferred locomotion hints for local UI polish. */
import type { MarketIntelState, PhysicalAnimState } from './types'

export function preferPhysical(
  intel: MarketIntelState,
  reducedMotion: boolean,
): PhysicalAnimState {
  if (reducedMotion) {
    if (intel === 'SLEEPING' || intel === 'MARKET_CLOSED') return 'sleeping'
    if (
      intel === 'RISK_BLOCKED' ||
      intel === 'INVALIDATION_WARNING' ||
      intel === 'DATA_STALE' ||
      intel === 'PROVIDER_OFFLINE'
    ) {
      return 'warning'
    }
    return 'sitting'
  }
  switch (intel) {
    case 'MARKET_MONITORING':
      return 'looking_around'
    case 'MARKET_CLOSED':
    case 'SLEEPING':
      return 'sleeping'
    case 'ANALYZING':
      return 'thinking'
    case 'WATCH_CALL':
    case 'WATCH_PUT':
      return 'inspecting_chart'
    case 'CONFIRMED_RESEARCH':
      return 'pointing'
    case 'WAITING_FOR_CONFIRMATION':
      return 'idle'
    case 'EXIT_MONITORING':
      return 'looking_around'
    case 'INVALIDATION_WARNING':
    case 'ECONOMIC_EVENT_WARNING':
    case 'RISK_BLOCKED':
    case 'DATA_STALE':
    case 'PROVIDER_OFFLINE':
      return 'warning'
    default:
      return 'idle'
  }
}
