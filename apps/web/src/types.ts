export type Timeframe = '1m' | '5m' | '15m' | '30m' | '1h' | '1d'

export type DataState =
  | 'LIVE'
  | 'DELAYED'
  | 'HISTORICAL'
  | 'SIMULATED'
  | 'STALE'
  | 'UNAVAILABLE'

export interface Candle {
  time: number
  open: number
  high: number
  low: number
  close: number
  volume?: number | null
  incomplete?: boolean
}

export interface Provenance {
  state: DataState
  source: string
  exchange_timestamp?: string | null
  retrieved_at: string
  data_age_seconds?: number | null
  known_feed_delay_seconds?: number | null
  provider_health: string
  warnings: string[]
}

export interface Quote {
  symbol: string
  price?: number | null
  change?: number | null
  change_percent?: number | null
  previous_close?: number | null
  volume?: number | null
  provenance: Provenance
}

export interface MarketStatus {
  symbol: string
  session: string
  is_open: boolean
  timezone: string
  as_of: string
  as_of_ny: string
  notes: string[]
}

export interface Indicators {
  ema9?: number | null
  ema21?: number | null
  ema50?: number | null
  sma200?: number | null
  vwap?: number | null
  rsi14?: number | null
  atr14?: number | null
  macd?: { macd: number; signal: number; histogram: number } | null
  bollinger?: { mid: number; upper: number; lower: number } | null
  ema9_series?: Array<number | null>
  ema21_series?: Array<number | null>
  ema50_series?: Array<number | null>
  vwap_series?: Array<number | null>
  times?: number[]
  session_open?: number | null
  session_high?: number | null
  session_low?: number | null
  previous_session_high?: number | null
  previous_session_low?: number | null
}

export interface StrategyResult {
  id: string
  strategy: string
  direction: 'BULLISH' | 'BEARISH' | 'NEUTRAL'
  evidence: string[]
  contradictions: string[]
  underlying_price?: number | null
  invalidation: string
  setup_score?: number | null
  data_quality: DataState
  note: string
}

export interface SignalState {
  id: string
  state: string
  strategy?: string | null
  direction?: string | null
  explanation: string
  live_recommendation: boolean
  data_quality: DataState
}

export interface MarketSnapshotResponse {
  symbol: string
  timeframe: string
  quote?: Quote
  candles: Candle[]
  status?: MarketStatus
  provenance?: Provenance
  previous_session_high?: number | null
  previous_session_low?: number | null
  live_allowed: boolean
  reason: string
  last_successful_update?: string | null
  indicators?: Indicators
  regime?: string
  strategies?: StrategyResult[]
  signals?: SignalState[]
  error?: string
}

export interface AiSettings {
  enabled: boolean
  provider: string
  model: string
  embedding_model: string
  base_url: string
  temperature: number
  timeout_seconds: number
  context_window: number
  max_concurrent_requests: number
  automatic_analysis: boolean
  cache_ttl_seconds: number
}

export interface AiStatus {
  provider: string
  connected: boolean
  base_url: string
  active_model: string
  embedding_model: string
  models: Array<{
    name: string
    is_embedding: boolean
    parameter_size?: string
    capabilities?: string[]
  }>
  last_checked?: string
  message: string
}

export interface OverlayToggles {
  ema9: boolean
  ema21: boolean
  ema50: boolean
  vwap: boolean
  volume: boolean
  rsi: boolean
  macd: boolean
  signals: boolean
}
