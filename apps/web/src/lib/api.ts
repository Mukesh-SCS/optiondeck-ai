import type { AiSettings, AiStatus, MarketSnapshotResponse, Timeframe } from '../types'
import { authHeaders, refreshSessionToken } from './session'

const json = async <T>(res: Response): Promise<T> => {
  if (!res.ok) throw new Error(`${res.status} ${res.statusText}`)
  return res.json() as Promise<T>
}

/** Authenticated fetch; on 401 after backend restart, refresh session token once and retry. */
export const apiFetch = async (input: string, init?: RequestInit): Promise<Response> => {
  const first = await fetch(input, {
    ...init,
    headers: authHeaders(init?.headers),
  })
  if (first.status !== 401) return first

  const token = await refreshSessionToken()
  if (!token) return first

  return fetch(input, {
    ...init,
    headers: authHeaders(init?.headers),
  })
}

export async function fetchSnapshot(
  timeframe: Timeframe,
  symbol = 'SPY',
): Promise<MarketSnapshotResponse> {
  const q = new URLSearchParams({ symbol, timeframe })
  return json(await apiFetch(`/api/market/snapshot?${q}`))
}

export async function fetchAiStatus(): Promise<AiStatus> {
  return json(await apiFetch('/api/ai/status'))
}

export async function fetchAiSettings(): Promise<AiSettings> {
  return json(await apiFetch('/api/ai/settings'))
}

export async function saveAiSettings(settings: AiSettings): Promise<AiSettings> {
  return json(
    await apiFetch('/api/ai/settings', {
      method: 'PUT',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(settings),
    }),
  )
}

export async function testAiConnection(provider?: string): Promise<AiStatus> {
  return json(
    await apiFetch('/api/ai/test-connection', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(provider ? { provider } : {}),
    }),
  )
}

export async function testAiInference(): Promise<Record<string, unknown>> {
  return json(await apiFetch('/api/ai/test-inference', { method: 'POST' }))
}

export async function analyzeMarket(
  mode?: 'offline' | 'fast' | 'specialist' | 'deep',
): Promise<Record<string, unknown>> {
  const q = mode ? `?mode=${encodeURIComponent(mode)}` : ''
  return json(await apiFetch(`/api/ai/analyze${q}`, { method: 'POST' }))
}

export async function switchAiProvider(provider: string): Promise<Record<string, unknown>> {
  return json(
    await apiFetch('/api/ai/provider', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ provider }),
    }),
  )
}

export async function fetchGeminiSecretStatus(): Promise<{
  configured: boolean
  source: string
  masked: string
}> {
  return json(await apiFetch('/api/ai/secrets/gemini'))
}

export async function saveGeminiApiKey(apiKey: string): Promise<Record<string, unknown>> {
  return json(
    await apiFetch('/api/ai/secrets/gemini', {
      method: 'PUT',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ api_key: apiKey }),
    }),
  )
}

export async function clearGeminiApiKey(): Promise<Record<string, unknown>> {
  return json(await apiFetch('/api/ai/secrets/gemini', { method: 'DELETE' }))
}

export async function fetchHealth(): Promise<Record<string, unknown>> {
  return json(await apiFetch('/api/health'))
}

export async function fetchDecision(): Promise<Record<string, unknown>> {
  return json(await apiFetch('/api/decision/current', { signal: AbortSignal.timeout(12000) }))
}

export async function fetchSkillsStatus(): Promise<Record<string, unknown>> {
  return json(await apiFetch('/api/skills/status', { signal: AbortSignal.timeout(12000) }))
}

export async function fetchTradePlans(): Promise<Record<string, unknown>> {
  return json(await apiFetch('/api/trade-plans', { signal: AbortSignal.timeout(12000) }))
}

export async function fetchRiskStatus(): Promise<Record<string, unknown>> {
  return json(await apiFetch('/api/risk/status', { signal: AbortSignal.timeout(12000) }))
}

export async function fetchScannerResults(): Promise<Record<string, unknown>> {
  return json(await apiFetch('/api/scanner/results'))
}

export async function fetchMtf(): Promise<Record<string, unknown>> {
  return json(await apiFetch('/api/market/multi-timeframe', { signal: AbortSignal.timeout(12000) }))
}

export async function fetchSignalHistory(): Promise<Record<string, unknown>> {
  return json(await apiFetch('/api/signals/history', { signal: AbortSignal.timeout(12000) }))
}

export async function fetchSignalById(id: string): Promise<Record<string, unknown>> {
  return json(await apiFetch(`/api/signals/${encodeURIComponent(id)}`))
}

export async function fetchWorkspacePrefs(): Promise<Record<string, unknown> | null> {
  try {
    const body = await json<{ ok: boolean; prefs: Record<string, unknown> | null }>(
      await apiFetch('/api/workspace'),
    )
    return body.prefs
  } catch {
    return null
  }
}

export async function saveWorkspacePrefs(prefs: unknown): Promise<void> {
  await apiFetch('/api/workspace', {
    method: 'PUT',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(prefs),
  })
}

export async function fetchDiagnostics(): Promise<Record<string, unknown>> {
  return json(await apiFetch('/api/diagnostics'))
}

export async function clearAiCache(): Promise<Record<string, unknown>> {
  return json(await apiFetch('/api/storage/clear-cache', { method: 'POST' }))
}

export async function fetchCompanionStatus(): Promise<import('../components/companion/types').CompanionSnapshot> {
  return json(await apiFetch('/api/companion/status', { signal: AbortSignal.timeout(6500) }))
}

export async function fetchCompanionSettings(): Promise<
  import('../components/companion/types').CompanionSettings
> {
  return json(await apiFetch('/api/companion/settings'))
}

export async function saveCompanionSettings(
  settings: import('../components/companion/types').CompanionSettings,
): Promise<import('../components/companion/types').CompanionSettings> {
  return json(
    await apiFetch('/api/companion/settings', {
      method: 'PUT',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(settings),
    }),
  )
}

export async function companionChat(
  message: string,
  opts?: { explain?: boolean },
): Promise<Record<string, unknown>> {
  return json(
    await apiFetch('/api/companion/chat', {
      signal: AbortSignal.timeout(opts?.explain ? 45000 : 12000),
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ message, explain: !!opts?.explain }),
    }),
  )
}

export async function companionAnalyze(): Promise<Record<string, unknown>> {
  return json(await apiFetch('/api/companion/analyze', { method: 'POST' }))
}

export async function acknowledgeCompanionAlert(alertId: string): Promise<Record<string, unknown>> {
  return json(
    await apiFetch('/api/companion/alerts/acknowledge', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ alert_id: alertId }),
    }),
  )
}

export async function clearCompanionHistory(): Promise<Record<string, unknown>> {
  return json(await apiFetch('/api/companion/history/clear', { method: 'POST' }))
}

export async function resetCompanionPosition(): Promise<Record<string, unknown>> {
  return json(await apiFetch('/api/companion/position/reset', { method: 'POST' }))
}
