import { fetchWorkspacePrefs, saveWorkspacePrefs } from '../lib/api'
import type { OverlayToggles, Timeframe } from '../types'

const KEY = 'optiondesk.workspace.v1'

export interface DrawingRecord {
  id: string
  kind: 'hline' | 'vline' | 'trend' | 'rect' | 'note'
  symbol: string
  points: Array<{ time?: number; price?: number }>
  color: string
  label?: string
  createdAt: string
}

export interface WorkspacePrefs {
  timeframe: Timeframe
  overlays: OverlayToggles
  showVolumePane: boolean
  showRsiPane: boolean
  showMacdPane: boolean
  sidebarCollapsed: boolean
  rightWidth: number
  bottomHeight: number
  followMarket: boolean
  drawings: DrawingRecord[]
  alertPrefs: {
    signalConfirmed: boolean
    signalInvalidated: boolean
    signalExpired: boolean
    provider: boolean
    ollama: boolean
    risk: boolean
  }
}

export const defaultOverlays: OverlayToggles = {
  ema9: true,
  ema21: true,
  ema50: true,
  sma200: false,
  vwap: true,
  bollinger: false,
  volume: true,
  rsi: true,
  macd: true,
  signals: true,
  sessionLevels: true,
  openingRange: true,
  planLevels: true,
}

export const defaultWorkspace: WorkspacePrefs = {
  timeframe: '5m',
  overlays: defaultOverlays,
  showVolumePane: true,
  showRsiPane: true,
  showMacdPane: true,
  sidebarCollapsed: false,
  rightWidth: 320,
  bottomHeight: 140,
  followMarket: true,
  drawings: [],
  alertPrefs: {
    signalConfirmed: true,
    signalInvalidated: true,
    signalExpired: true,
    provider: true,
    ollama: true,
    risk: true,
  },
}

function mergePrefs(parsed: Partial<WorkspacePrefs>): WorkspacePrefs {
  return {
    ...defaultWorkspace,
    ...parsed,
    overlays: { ...defaultOverlays, ...parsed.overlays },
    alertPrefs: { ...defaultWorkspace.alertPrefs, ...parsed.alertPrefs },
    drawings: Array.isArray(parsed.drawings) ? parsed.drawings : [],
  }
}

/** Synchronous local fallback (Vite / offline). Prefer loadWorkspaceAsync on boot. */
export function loadWorkspace(): WorkspacePrefs {
  try {
    const raw = localStorage.getItem(KEY)
    if (!raw) return { ...defaultWorkspace, overlays: { ...defaultOverlays } }
    const parsed = JSON.parse(raw) as Partial<WorkspacePrefs>
    return mergePrefs(parsed)
  } catch {
    return { ...defaultWorkspace, overlays: { ...defaultOverlays } }
  }
}

/** Load from AppData-backed API first (survives ephemeral desktop ports), then localStorage. */
export async function loadWorkspaceAsync(): Promise<WorkspacePrefs> {
  const remote = await fetchWorkspacePrefs()
  if (remote && typeof remote === 'object') {
    const merged = mergePrefs(remote as Partial<WorkspacePrefs>)
    try {
      localStorage.setItem(KEY, JSON.stringify(merged))
    } catch {
      /* ignore */
    }
    return merged
  }
  return loadWorkspace()
}

export function saveWorkspace(prefs: WorkspacePrefs) {
  try {
    localStorage.setItem(KEY, JSON.stringify(prefs))
  } catch {
    /* quota / private mode */
  }
  void saveWorkspacePrefs(prefs).catch(() => {
    /* API may be unavailable during early boot */
  })
}
