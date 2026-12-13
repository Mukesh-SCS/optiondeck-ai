export type PhysicalAnimState =
  | 'idle'
  | 'blinking'
  | 'walking_left'
  | 'walking_right'
  | 'running'
  | 'jumping'
  | 'sitting'
  | 'sleeping'
  | 'waking_up'
  | 'looking_around'
  | 'inspecting_chart'
  | 'thinking'
  | 'reading_news'
  | 'pointing'
  | 'warning'
  | 'greeting'
  | 'dragged'

export type MarketIntelState =
  | 'MARKET_MONITORING'
  | 'MARKET_CLOSED'
  | 'ANALYZING'
  | 'WATCH_CALL'
  | 'WATCH_PUT'
  | 'CONFIRMED_RESEARCH'
  | 'WAITING_FOR_CONFIRMATION'
  | 'EXIT_MONITORING'
  | 'INVALIDATION_WARNING'
  | 'ECONOMIC_EVENT_WARNING'
  | 'RISK_BLOCKED'
  | 'DATA_STALE'
  | 'PROVIDER_OFFLINE'
  | 'SLEEPING'

export interface CompanionAlert {
  alert_id: string
  dedupe_key: string
  emitted_at: string
  symbol: string
  strategy: string
  signal_id: string | null
  trigger_timestamp: string
  research_state: string
  supporting_evidence: string[]
  invalidation_condition: string | null
  data_quality: string
  live_options_eligible: boolean
  title: string
  body: string
  severity: 'info' | 'warning' | 'critical'
  category: string
  acknowledged: boolean
  explanation: string
  /** ISO timestamp when the research plan expires, if known. */
  plan_expires_at?: string | null
  source_url?: string | null
}

export interface CompanionSnapshot {
  enabled: boolean
  pet_name: string
  physical: PhysicalAnimState
  market_intel: MarketIntelState
  bubble: string | null
  last_signal_id: string | null
  last_event_at: string | null
  provider_label: string
  data_quality: string
  alerts: CompanionAlert[]
  resting_x: number
  resting_y: number
  size_scale: number
  reduced_motion: boolean
  display_mode: string
}

export interface CompanionSettings {
  enabled: boolean
  pet_name: string
  display_mode: string
  pet_size: number
  animation_speed: number
  movement_frequency: number
  always_on_top: boolean
  click_through: boolean
  reduced_motion: boolean
  automatic_monitoring: boolean
  premarket_monitoring: boolean
  sleep_when_market_closes: boolean
  call_research_alerts: boolean
  put_research_alerts: boolean
  exit_invalidation_alerts: boolean
  risk_alerts: boolean
  news_alerts: boolean
  economic_event_alerts: boolean
  notification_sounds: boolean
  text_to_speech: boolean
  alert_cooldown_seconds: number
  analysis_mode: string
  max_cloud_requests_per_hour: number
}
