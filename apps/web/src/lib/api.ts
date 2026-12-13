import type { AiSettings, AiStatus, MarketSnapshotResponse, Timeframe } from '../types'
import { authHeaders } from './session'

const json = async <T>(res: Response): Promise<T> => {
  if (!res.ok) throw new Error(`${res.status} ${res.statusText}`)
  return res.json() as Promise<T>
}

const apiFetch = (input: string, init?: RequestInit) =>
  fetch(input, {
    ...init,
    headers: authHeaders(init?.headers),
  })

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

export async function testAiConnection(): Promise<AiStatus> {
  return json(await apiFetch('/api/ai/test-connection', { method: 'POST' }))
}

export async function testAiInference(): Promise<Record<string, unknown>> {
  return json(await apiFetch('/api/ai/test-inference', { method: 'POST' }))
}

export async function analyzeMarket(): Promise<Record<string, unknown>> {
  return json(await apiFetch('/api/ai/analyze', { method: 'POST' }))
}

export async function fetchHealth(): Promise<Record<string, unknown>> {
  return json(await apiFetch('/api/health'))
}

export async function fetchDecision(): Promise<Record<string, unknown>> {
  return json(await apiFetch('/api/decision/current'))
}

export async function fetchSkillsStatus(): Promise<Record<string, unknown>> {
  return json(await apiFetch('/api/skills/status'))
}

export async function fetchTradePlans(): Promise<Record<string, unknown>> {
  return json(await apiFetch('/api/trade-plans'))
}

export async function fetchRiskStatus(): Promise<Record<string, unknown>> {
  return json(await apiFetch('/api/risk/status'))
}

export async function fetchScannerResults(): Promise<Record<string, unknown>> {
  return json(await apiFetch('/api/scanner/results'))
}

export async function fetchMtf(): Promise<Record<string, unknown>> {
  return json(await apiFetch('/api/market/multi-timeframe'))
}

export async function fetchSignalHistory(): Promise<Record<string, unknown>> {
  return json(await apiFetch('/api/signals/history'))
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
