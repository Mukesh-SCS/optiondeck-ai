import type { AiSettings, AiStatus, MarketSnapshotResponse, Timeframe } from '../types'

const json = async <T>(res: Response): Promise<T> => {
  if (!res.ok) throw new Error(`${res.status} ${res.statusText}`)
  return res.json() as Promise<T>
}

export async function fetchSnapshot(
  timeframe: Timeframe,
  symbol = 'SPY',
): Promise<MarketSnapshotResponse> {
  const q = new URLSearchParams({ symbol, timeframe })
  return json(await fetch(`/api/market/snapshot?${q}`))
}

export async function fetchAiStatus(): Promise<AiStatus> {
  return json(await fetch('/api/ai/status'))
}

export async function fetchAiSettings(): Promise<AiSettings> {
  return json(await fetch('/api/ai/settings'))
}

export async function saveAiSettings(settings: AiSettings): Promise<AiSettings> {
  return json(
    await fetch('/api/ai/settings', {
      method: 'PUT',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(settings),
    }),
  )
}

export async function testAiConnection(): Promise<AiStatus> {
  return json(await fetch('/api/ai/test-connection', { method: 'POST' }))
}

export async function testAiInference(): Promise<Record<string, unknown>> {
  return json(await fetch('/api/ai/test-inference', { method: 'POST' }))
}

export async function analyzeMarket(): Promise<Record<string, unknown>> {
  return json(await fetch('/api/ai/analyze', { method: 'POST' }))
}

export async function fetchHealth(): Promise<Record<string, unknown>> {
  return json(await fetch('/api/health'))
}

export async function fetchDecision(): Promise<Record<string, unknown>> {
  return json(await fetch('/api/decision/current'))
}

export async function fetchSkillsStatus(): Promise<Record<string, unknown>> {
  return json(await fetch('/api/skills/status'))
}

export async function fetchTradePlans(): Promise<Record<string, unknown>> {
  return json(await fetch('/api/trade-plans'))
}

export async function fetchRiskStatus(): Promise<Record<string, unknown>> {
  return json(await fetch('/api/risk/status'))
}

export async function fetchScannerResults(): Promise<Record<string, unknown>> {
  return json(await fetch('/api/scanner/results'))
}

export async function fetchMtf(): Promise<Record<string, unknown>> {
  return json(await fetch('/api/market/multi-timeframe'))
}

export async function fetchSignalHistory(): Promise<Record<string, unknown>> {
  return json(await fetch('/api/signals/history'))
}

export async function fetchSignalById(id: string): Promise<Record<string, unknown>> {
  return json(await fetch(`/api/signals/${encodeURIComponent(id)}`))
}
