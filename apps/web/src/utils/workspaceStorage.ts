import { fetchWorkspacePrefs, saveWorkspacePrefs } from '../lib/api'
import type { NavId, OverlayToggles, Timeframe } from '../types'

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

export type ThemeId = 'dark' | 'light'
export type DensityId = 'comfortable' | 'compact'
export type FontScaleId = 'sm' | 'md' | 'lg'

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
  /** Restored as the active page after restart. */
  startupPage: NavId
  defaultInstrument: string
  marketTimezone: string
  theme: ThemeId
  density: DensityId
  fontScale: FontScaleId
  startMaximized: boolean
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
  startupPage: 'terminal',
  defaultInstrument: 'SPY',
  marketTimezone: 'America/New_York',
  theme: 'dark',
  density: 'comfortable',
  fontScale: 'lg',
  startMaximized: false,
}

const NAV_IDS: NavId[] = [
  'terminal',
  'options',
  'ai',
  'news',
  'positions',
  'timemachine',
  'strategies',
  'journal',
  'settings',
]

function asNavId(v: unknown): NavId {
  return typeof v === 'string' && (NAV_IDS as string[]).includes(v)
    ? (v as NavId)
    : 'terminal'
}

function mergePrefs(parsed: Partial<WorkspacePrefs>): WorkspacePrefs {
  return {
    ...defaultWorkspace,
    ...parsed,
    overlays: { ...defaultOverlays, ...parsed.overlays },
    alertPrefs: { ...defaultWorkspace.alertPrefs, ...parsed.alertPrefs },
    drawings: Array.isArray(parsed.drawings) ? parsed.drawings : [],
    startupPage: asNavId(parsed.startupPage ?? defaultWorkspace.startupPage),
    theme: parsed.theme === 'light' ? 'light' : 'dark',
    density: parsed.density === 'compact' ? 'compact' : 'comfortable',
    fontScale:
      parsed.fontScale === 'sm' || parsed.fontScale === 'lg' ? parsed.fontScale : 'md',
  }
}

/** Apply theme / density / font CSS variables on documentElement. */
export function applyAppearance(prefs: Pick<WorkspacePrefs, 'theme' | 'density' | 'fontScale'>) {
  if (typeof document === "undefined") return
  const root = document.documentElement
  root.dataset.theme = prefs.theme
  root.dataset.density = prefs.density
  root.dataset.fontScale = prefs.fontScale
  // Colors come from index.css `[data-theme=…]` rules; clear inline overrides
  // so light/dark backgrounds and text stay in sync.
  for (const key of [
    '--bg',
    '--bg-panel',
    '--bg-elevated',
    '--border',
    '--text',
    '--muted',
    '--green',
    '--red',
    '--amber',
    '--accent',
    '--chart-bg',
    '--chart-grid',
  ]) {
    root.style.removeProperty(key)
  }
  const size = prefs.fontScale === 'sm' ? '13px' : prefs.fontScale === 'lg' ? '15px' : '14px'
  root.style.fontSize = size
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
  applyAppearance(prefs)
  void saveWorkspacePrefs(prefs).catch(() => {
    /* API may be unavailable during early boot */
  })
}
