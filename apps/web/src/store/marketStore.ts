import { create } from 'zustand'
import type {
  AiSettings,
  AiStatus,
  AppAlert,
  DrawingTool,
  MarketSnapshotResponse,
  NavId,
  OverlayToggles,
  Timeframe,
} from '../types'
import {
  applyAppearance,
  defaultOverlays,
  defaultWorkspace,
  loadWorkspace,
  saveWorkspace,
  type DensityId,
  type DrawingRecord,
  type FontScaleId,
  type ThemeId,
  type WorkspacePrefs,
} from '../utils/workspaceStorage'

export type { NavId }

export type BottomTab = 'signals' | 'lifecycle' | 'plans' | 'provider' | 'logs' | 'alerts'

interface MarketState {
  symbol: string
  timeframe: Timeframe
  strategyTimeframe: string
  snapshot: MarketSnapshotResponse | null
  decision: Record<string, unknown> | null
  skills: Record<string, unknown> | null
  plans: Record<string, unknown> | null
  risk: Record<string, unknown> | null
  mtf: Record<string, unknown> | null
  signalHistory: Record<string, unknown>[]
  selectedSignalId: string | null
  loading: boolean
  error: string | null
  wsConnected: boolean
  lastWsMessageAt: string | null
  lastRevision: number
  aiStatus: AiStatus | null
  aiSettings: AiSettings | null
  aiAnalysis: Record<string, unknown> | null
  aiBusy: boolean
  /** Live per-role progress keyed by role; ignore events from older run_id. */
  aiProgressRunId: string | null
  aiRoleProgress: Record<string, { status: string; detail?: string; at?: string }>
  nav: NavId
  overlays: OverlayToggles
  showVolumePane: boolean
  showRsiPane: boolean
  showMacdPane: boolean
  sidebarCollapsed: boolean
  rightWidth: number
  bottomHeight: number
  followMarket: boolean
  drawings: DrawingRecord[]
  drawingTool: DrawingTool
  alertPrefs: WorkspacePrefs['alertPrefs']
  alerts: AppAlert[]
  bottomTab: BottomTab
  startupPage: NavId
  defaultInstrument: string
  marketTimezone: string
  theme: ThemeId
  density: DensityId
  fontScale: FontScaleId
  startMaximized: boolean
  ohlcvHover: {
    time?: number
    open?: number
    high?: number
    low?: number
    close?: number
    volume?: number
  } | null
  setTimeframe: (tf: Timeframe) => void
  setSnapshot: (s: MarketSnapshotResponse | null) => void
  setDecision: (d: Record<string, unknown> | null) => void
  setSkills: (s: Record<string, unknown> | null) => void
  setPlans: (p: Record<string, unknown> | null) => void
  setRisk: (r: Record<string, unknown> | null) => void
  setMtf: (m: Record<string, unknown> | null) => void
  setSignalHistory: (rows: Record<string, unknown>[]) => void
  setSelectedSignalId: (id: string | null) => void
  setLoading: (v: boolean) => void
  setError: (e: string | null) => void
  setWsConnected: (v: boolean) => void
  setLastWsMessageAt: (v: string | null) => void
  setLastRevision: (n: number) => void
  setAiStatus: (s: AiStatus | null) => void
  setAiSettings: (s: AiSettings | null) => void
  setAiAnalysis: (a: Record<string, unknown> | null) => void
  setAiBusy: (v: boolean) => void
  applyAiProgress: (ev: {
    run_id: string
    role: string
    status: string
    detail?: string | null
    at?: string
  }) => void
  clearAiProgress: () => void
  setNav: (n: NavId) => void
  toggleOverlay: (k: keyof OverlayToggles) => void
  setOverlays: (o: OverlayToggles) => void
  setShowVolumePane: (v: boolean) => void
  setShowRsiPane: (v: boolean) => void
  setShowMacdPane: (v: boolean) => void
  setSidebarCollapsed: (v: boolean) => void
  setRightWidth: (n: number) => void
  setBottomHeight: (n: number) => void
  setFollowMarket: (v: boolean) => void
  setDrawingTool: (t: DrawingTool) => void
  setDrawings: (d: DrawingRecord[]) => void
  addDrawing: (d: DrawingRecord) => void
  removeDrawing: (id: string) => void
  setAlertPrefs: (p: Partial<WorkspacePrefs['alertPrefs']>) => void
  setStartupPage: (n: NavId) => void
  setDefaultInstrument: (s: string) => void
  setMarketTimezone: (s: string) => void
  setTheme: (t: ThemeId) => void
  setDensity: (d: DensityId) => void
  setFontScale: (f: FontScaleId) => void
  setStartMaximized: (v: boolean) => void
  pushAlert: (a: Omit<AppAlert, 'read'>) => void
  markAlertRead: (id: string) => void
  clearAlerts: () => void
  setBottomTab: (t: BottomTab) => void
  setOhlcvHover: (v: MarketState['ohlcvHover']) => void
  persistWorkspace: () => void
  restoreDefaults: () => void
  hydrateWorkspace: (prefs: WorkspacePrefs) => void
}

const saved = loadWorkspace()

function workspaceSlice(s: MarketState): WorkspacePrefs {
  return {
    timeframe: s.timeframe,
    overlays: s.overlays,
    showVolumePane: s.showVolumePane,
    showRsiPane: s.showRsiPane,
    showMacdPane: s.showMacdPane,
    sidebarCollapsed: s.sidebarCollapsed,
    rightWidth: s.rightWidth,
    bottomHeight: s.bottomHeight,
    followMarket: s.followMarket,
    drawings: s.drawings,
    alertPrefs: s.alertPrefs,
    startupPage: s.startupPage,
    defaultInstrument: s.defaultInstrument,
    marketTimezone: s.marketTimezone,
    theme: s.theme,
    density: s.density,
    fontScale: s.fontScale,
    startMaximized: s.startMaximized,
  }
}

export const useMarketStore = create<MarketState>((set, get) => ({
  symbol: 'SPY',
  timeframe: saved.timeframe,
  strategyTimeframe: '5m',
  snapshot: null,
  decision: null,
  skills: null,
  plans: null,
  risk: null,
  mtf: null,
  signalHistory: [],
  selectedSignalId: null,
  loading: true,
  error: null,
  wsConnected: false,
  lastWsMessageAt: null,
  lastRevision: 0,
  aiStatus: null,
  aiSettings: null,
  aiAnalysis: null,
  aiBusy: false,
  aiProgressRunId: null,
  aiRoleProgress: {},
  nav: saved.startupPage,
  overlays: { ...defaultOverlays, ...saved.overlays },
  showVolumePane: saved.showVolumePane,
  showRsiPane: saved.showRsiPane,
  showMacdPane: saved.showMacdPane,
  sidebarCollapsed: saved.sidebarCollapsed,
  rightWidth: saved.rightWidth,
  bottomHeight: saved.bottomHeight,
  followMarket: saved.followMarket,
  drawings: saved.drawings,
  drawingTool: 'none',
  alertPrefs: saved.alertPrefs,
  alerts: [],
  bottomTab: 'signals',
  startupPage: saved.startupPage,
  defaultInstrument: saved.defaultInstrument,
  marketTimezone: saved.marketTimezone,
  theme: saved.theme,
  density: saved.density,
  fontScale: saved.fontScale,
  startMaximized: saved.startMaximized,
  ohlcvHover: null,
  setTimeframe: (timeframe) => {
    set({ timeframe })
    get().persistWorkspace()
  },
  setSnapshot: (snapshot) =>
    set({
      snapshot,
      strategyTimeframe:
        (snapshot?.strategy_timeframe as string | undefined) ??
        get().strategyTimeframe,
    }),
  setDecision: (decision) => set({ decision }),
  setSkills: (skills) => set({ skills }),
  setPlans: (plans) => set({ plans }),
  setRisk: (risk) => set({ risk }),
  setMtf: (mtf) => set({ mtf }),
  setSignalHistory: (signalHistory) => set({ signalHistory }),
  setSelectedSignalId: (selectedSignalId) => set({ selectedSignalId }),
  setLoading: (loading) => set({ loading }),
  setError: (error) => set({ error }),
  setWsConnected: (wsConnected) => set({ wsConnected }),
  setLastWsMessageAt: (lastWsMessageAt) => set({ lastWsMessageAt }),
  setLastRevision: (lastRevision) => set({ lastRevision }),
  setAiStatus: (aiStatus) => set({ aiStatus }),
  setAiSettings: (aiSettings) => set({ aiSettings }),
  setAiAnalysis: (aiAnalysis) => set({ aiAnalysis }),
  setAiBusy: (aiBusy) => set({ aiBusy }),
  clearAiProgress: () => set({ aiProgressRunId: null, aiRoleProgress: {} }),
  applyAiProgress: (ev) =>
    set((state) => {
      // Ignore stale events from an older run once a newer run_id is active.
      if (state.aiProgressRunId && state.aiProgressRunId !== ev.run_id) {
        if (ev.status !== 'queued') return state
        // A queued event for a different run starts a fresh progress board.
        return {
          aiProgressRunId: ev.run_id,
          aiRoleProgress: {
            [ev.role]: {
              status: ev.status,
              detail: ev.detail ?? undefined,
              at: ev.at,
            },
          },
        }
      }
      return {
        aiProgressRunId: ev.run_id,
        aiRoleProgress: {
          ...state.aiRoleProgress,
          [ev.role]: {
            status: ev.status,
            detail: ev.detail ?? undefined,
            at: ev.at,
          },
        },
      }
    }),
  setNav: (nav) => set({ nav }),
  setStartupPage: (startupPage) => {
    set({ startupPage })
    get().persistWorkspace()
  },
  setDefaultInstrument: (defaultInstrument) => {
    set({ defaultInstrument: defaultInstrument.toUpperCase() || 'SPY', symbol: defaultInstrument.toUpperCase() || 'SPY' })
    get().persistWorkspace()
  },
  setMarketTimezone: (marketTimezone) => {
    set({ marketTimezone })
    get().persistWorkspace()
  },
  setTheme: (theme) => {
    set({ theme })
    applyAppearance({ theme, density: get().density, fontScale: get().fontScale })
    get().persistWorkspace()
  },
  setDensity: (density) => {
    set({ density })
    applyAppearance({ theme: get().theme, density, fontScale: get().fontScale })
    get().persistWorkspace()
  },
  setFontScale: (fontScale) => {
    set({ fontScale })
    applyAppearance({ theme: get().theme, density: get().density, fontScale })
    get().persistWorkspace()
  },
  setStartMaximized: (startMaximized) => {
    set({ startMaximized })
    get().persistWorkspace()
  },
  toggleOverlay: (k) => {
    set((s) => ({ overlays: { ...s.overlays, [k]: !s.overlays[k] } }))
    get().persistWorkspace()
  },
  setOverlays: (overlays) => {
    set({ overlays })
    get().persistWorkspace()
  },
  setShowVolumePane: (showVolumePane) => {
    set({ showVolumePane })
    get().persistWorkspace()
  },
  setShowRsiPane: (showRsiPane) => {
    set({ showRsiPane })
    get().persistWorkspace()
  },
  setShowMacdPane: (showMacdPane) => {
    set({ showMacdPane })
    get().persistWorkspace()
  },
  setSidebarCollapsed: (sidebarCollapsed) => {
    set({ sidebarCollapsed })
    get().persistWorkspace()
  },
  setRightWidth: (rightWidth) => {
    set({ rightWidth: Math.min(480, Math.max(260, rightWidth)) })
    get().persistWorkspace()
  },
  setBottomHeight: (bottomHeight) => {
    set({ bottomHeight: Math.min(320, Math.max(96, bottomHeight)) })
    get().persistWorkspace()
  },
  setFollowMarket: (followMarket) => {
    set({ followMarket })
    get().persistWorkspace()
  },
  setDrawingTool: (drawingTool) => set({ drawingTool }),
  setDrawings: (drawings) => {
    set({ drawings })
    get().persistWorkspace()
  },
  addDrawing: (d) => {
    set((s) => ({ drawings: [...s.drawings, d] }))
    get().persistWorkspace()
  },
  removeDrawing: (id) => {
    set((s) => ({ drawings: s.drawings.filter((x) => x.id !== id) }))
    get().persistWorkspace()
  },
  setAlertPrefs: (p) => {
    set((s) => ({ alertPrefs: { ...s.alertPrefs, ...p } }))
    get().persistWorkspace()
  },
  pushAlert: (a) =>
    set((s) => {
      if (s.alerts.some((x) => x.id === a.id)) return s
      const next = [{ ...a, read: false }, ...s.alerts].slice(0, 200)
      return { alerts: next }
    }),
  markAlertRead: (id) =>
    set((s) => ({
      alerts: s.alerts.map((a) => (a.id === id ? { ...a, read: true } : a)),
    })),
  clearAlerts: () => set({ alerts: [] }),
  setBottomTab: (bottomTab) => set({ bottomTab }),
  setOhlcvHover: (ohlcvHover) => set({ ohlcvHover }),
  persistWorkspace: () => saveWorkspace(workspaceSlice(get())),
  hydrateWorkspace: (prefs) => {
    applyAppearance(prefs)
    set({
      timeframe: prefs.timeframe,
      overlays: { ...defaultOverlays, ...prefs.overlays },
      showVolumePane: prefs.showVolumePane,
      showRsiPane: prefs.showRsiPane,
      showMacdPane: prefs.showMacdPane,
      sidebarCollapsed: prefs.sidebarCollapsed,
      rightWidth: prefs.rightWidth,
      bottomHeight: prefs.bottomHeight,
      followMarket: prefs.followMarket,
      drawings: prefs.drawings,
      alertPrefs: prefs.alertPrefs,
      startupPage: prefs.startupPage,
      defaultInstrument: prefs.defaultInstrument,
      marketTimezone: prefs.marketTimezone,
      theme: prefs.theme,
      density: prefs.density,
      fontScale: prefs.fontScale,
      startMaximized: prefs.startMaximized,
      nav: prefs.startupPage,
      symbol: prefs.defaultInstrument || 'SPY',
    })
  },
  restoreDefaults: () => {
    applyAppearance(defaultWorkspace)
    set({
      overlays: { ...defaultOverlays },
      showVolumePane: defaultWorkspace.showVolumePane,
      showRsiPane: defaultWorkspace.showRsiPane,
      showMacdPane: defaultWorkspace.showMacdPane,
      rightWidth: defaultWorkspace.rightWidth,
      bottomHeight: defaultWorkspace.bottomHeight,
      followMarket: defaultWorkspace.followMarket,
      alertPrefs: { ...defaultWorkspace.alertPrefs },
      startupPage: defaultWorkspace.startupPage,
      defaultInstrument: defaultWorkspace.defaultInstrument,
      marketTimezone: defaultWorkspace.marketTimezone,
      theme: defaultWorkspace.theme,
      density: defaultWorkspace.density,
      fontScale: defaultWorkspace.fontScale,
      startMaximized: defaultWorkspace.startMaximized,
    })
    get().persistWorkspace()
  },
}))
