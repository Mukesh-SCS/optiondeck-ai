export type Timeframe = '1m' | '5m' | '15m' | '30m' | '1h' | '1d'

export type NavId =
  | 'terminal'
  | 'options'
  | 'ai'
  | 'news'
  | 'positions'
  | 'timemachine'
  | 'strategies'
  | 'journal'
  | 'settings'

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
  exchange_timestamp?: string | null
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
  sma200_series?: Array<number | null>
  vwap_series?: Array<number | null>
  rsi14_series?: Array<number | null>
  macd_series?: Array<number | null>
  macd_signal_series?: Array<number | null>
  macd_hist_series?: Array<number | null>
  bb_upper_series?: Array<number | null>
  bb_mid_series?: Array<number | null>
  bb_lower_series?: Array<number | null>
  times?: number[]
  session_open?: number | null
  session_high?: number | null
  session_low?: number | null
  previous_session_high?: number | null
  previous_session_low?: number | null
  or_high?: number | null
  or_low?: number | null
}

export interface StrategyResult {
  id: string
  strategy: string
  direction: 'BULLISH' | 'BEARISH' | 'NEUTRAL' | string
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

/** Canonical scan hit from skill-engine */
export interface ScanHit {
  strategy_id: string
  strategy_version: string
  symbol: string
  trading_session: string
  direction: string
  setup_state: string
  lifecycle: string
  trigger_candle_time: number
  trigger_close: number
  supporting_evidence: Array<{ text?: string; kind?: string } | string>
  contradicting_evidence: Array<{ text?: string; kind?: string } | string>
  price_levels: Array<{ name: string; price: number }>
  invalidation_condition: string
  expiration_condition: string
  signal_id: string
  data_provenance?: string
}

export interface TradePlan {
  plan_id: string
  signal_id: string
  strategy_id: string
  direction: string
  reference_entry_price: number
  structural_invalidation: number
  hypothetical_targets: number[]
  risk_distance: number
  reward_distance: number
  reward_to_risk: number
  trigger_timestamp: string
  plan_expiration: string
  time_based_exit: string
  limitations: string[]
}

export interface DecisionSnapshot {
  symbol: string
  directional_state: string
  live_options_eligibility: string
  market_regime: string
  selected_signal_id?: string | null
  call_setup?: ScanHit | null
  put_setup?: ScanHit | null
  entry?: Record<string, unknown> | null
  trade_plan?: TradePlan | null
  supporting_evidence?: Array<{ text?: string } | string>
  contradicting_evidence?: Array<{ text?: string } | string>
  missing_requirements?: string[]
  risk_reasons?: string[]
  evaluated_at?: string | null
  data_timestamp?: string | null
  conflict_explanation?: string | null
}

export interface MarketSnapshotResponse {
  symbol: string
  timeframe: string
  chart_timeframe?: string
  strategy_timeframe?: string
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
  regime?: string | Record<string, unknown>
  decision?: DecisionSnapshot | Record<string, unknown>
  strategies?: StrategyResult[] | ScanHit[]
  signals?: SignalState[] | ScanHit[]
  research_evaluated_at?: string | null
  timestamps?: {
    provider_retrieved_at?: string
    exchange_data_at?: string | null
    research_evaluated_at?: string | null
  }
  error?: string
}

export interface AiSettings {
  enabled: boolean
  provider: string
  model: string
  gemini_model: string
  embedding_model: string
  base_url: string
  temperature: number
  timeout_seconds: number
  analysis_budget_seconds: number
  context_window: number
  max_output_tokens: number
  max_concurrent_requests: number
  automatic_analysis: boolean
  cache_ttl_seconds: number
  analysis_mode: string
  cloud_opt_in: boolean
  keep_alive?: string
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
  analysis_mode?: string
  cloud_opt_in?: boolean
  gemini_key?: {
    configured: boolean
    source: string
    masked: string
  }
}

export interface OverlayToggles {
  ema9: boolean
  ema21: boolean
  ema50: boolean
  sma200: boolean
  vwap: boolean
  bollinger: boolean
  volume: boolean
  rsi: boolean
  macd: boolean
  signals: boolean
  sessionLevels: boolean
  openingRange: boolean
  planLevels: boolean
}

export interface AppAlert {
  id: string
  category: 'signal' | 'provider' | 'ollama' | 'risk' | 'data'
  title: string
  detail: string
  at: string
  read: boolean
}

export type DrawingTool = 'none' | 'hline' | 'vline' | 'trend' | 'rect' | 'measure' | 'note'
