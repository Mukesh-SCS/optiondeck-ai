import { create } from 'zustand'
import type {
  AiSettings,
  AiStatus,
  MarketSnapshotResponse,
  OverlayToggles,
  Timeframe,
} from '../types'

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

interface MarketState {
  symbol: string
  timeframe: Timeframe
  snapshot: MarketSnapshotResponse | null
  loading: boolean
  error: string | null
  wsConnected: boolean
  lastWsMessageAt: string | null
  aiStatus: AiStatus | null
  aiSettings: AiSettings | null
  aiAnalysis: Record<string, unknown> | null
  aiBusy: boolean
  nav: NavId
  overlays: OverlayToggles
  setTimeframe: (tf: Timeframe) => void
  setSnapshot: (s: MarketSnapshotResponse | null) => void
  setLoading: (v: boolean) => void
  setError: (e: string | null) => void
  setWsConnected: (v: boolean) => void
  setLastWsMessageAt: (v: string | null) => void
  setAiStatus: (s: AiStatus | null) => void
  setAiSettings: (s: AiSettings | null) => void
  setAiAnalysis: (a: Record<string, unknown> | null) => void
  setAiBusy: (v: boolean) => void
  setNav: (n: NavId) => void
  toggleOverlay: (k: keyof OverlayToggles) => void
}

export const useMarketStore = create<MarketState>((set) => ({
  symbol: 'SPY',
  timeframe: '5m',
  snapshot: null,
  loading: true,
  error: null,
  wsConnected: false,
  lastWsMessageAt: null,
  aiStatus: null,
  aiSettings: null,
  aiAnalysis: null,
  aiBusy: false,
  nav: 'terminal',
  overlays: {
    ema9: true,
    ema21: true,
    ema50: true,
    vwap: true,
    volume: true,
    rsi: true,
    macd: true,
    signals: true,
  },
  setTimeframe: (timeframe) => set({ timeframe }),
  setSnapshot: (snapshot) => set({ snapshot }),
  setLoading: (loading) => set({ loading }),
  setError: (error) => set({ error }),
  setWsConnected: (wsConnected) => set({ wsConnected }),
  setLastWsMessageAt: (lastWsMessageAt) => set({ lastWsMessageAt }),
  setAiStatus: (aiStatus) => set({ aiStatus }),
  setAiSettings: (aiSettings) => set({ aiSettings }),
  setAiAnalysis: (aiAnalysis) => set({ aiAnalysis }),
  setAiBusy: (aiBusy) => set({ aiBusy }),
  setNav: (nav) => set({ nav }),
  toggleOverlay: (k) =>
    set((s) => ({ overlays: { ...s.overlays, [k]: !s.overlays[k] } })),
}))
