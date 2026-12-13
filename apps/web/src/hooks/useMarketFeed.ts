import { useEffect, useRef } from 'react'
import {
  fetchAiSettings,
  fetchAiStatus,
  fetchDecision,
  fetchMtf,
  fetchRiskStatus,
  fetchSignalHistory,
  fetchSkillsStatus,
  fetchSnapshot,
  fetchTradePlans,
} from '../lib/api'
import { useMarketStore } from '../store/marketStore'
import { wsUrl } from '../lib/session'
import type { MarketSnapshotResponse, Timeframe } from '../types'

let refreshing = false
let queued = false

async function refreshResearch() {
  if (refreshing) { queued = true; return }
  refreshing = true
  const store = useMarketStore.getState()
  try {
    await Promise.allSettled([
      fetchDecision().then(store.setDecision),
      fetchSkillsStatus().then(store.setSkills),
      fetchTradePlans().then(store.setPlans),
      fetchRiskStatus().then(store.setRisk),
      fetchMtf().then(store.setMtf),
      fetchSignalHistory().then(hist =>
        store.setSignalHistory((hist.signals as Record<string, unknown>[] | undefined) ?? [])),
    ])
  } finally {
    refreshing = false
    if (queued) {
      queued = false
      void refreshResearch()
    }
  }
}

function applySnapshot(payload: unknown, preferRevision: boolean) {
  const store = useMarketStore.getState()
  let snap: MarketSnapshotResponse | null = null
  let revision = 0

  if (payload && typeof payload === 'object') {
    const p = payload as Record<string, unknown>
    revision = Number(p.revision ?? p.seq ?? 0) || 0
    if (p.snapshot && typeof p.snapshot === 'object') {
      const inner = p.snapshot as MarketSnapshotResponse
      snap = {
        ...inner,
        indicators:
          (p.indicators as MarketSnapshotResponse['indicators']) ?? inner.indicators,
      }
    } else if ('candles' in p) {
      snap = p as unknown as MarketSnapshotResponse
    }
  }

  if (!snap) return

  if (preferRevision && revision > 0 && revision < store.lastRevision) {
    return
  }
  if (revision > 0) store.setLastRevision(revision)

  // Chart TF independence: only accept candles matching selected chart TF when present
  const chartTf = store.timeframe
  if (snap.timeframe && snap.timeframe !== chartTf && snap.chart_timeframe !== chartTf) {
    // Still merge research fields if present
    const prev = store.snapshot
    if (prev) {
      store.setSnapshot({
        ...prev,
        decision: snap.decision ?? prev.decision,
        strategies: snap.strategies ?? prev.strategies,
        signals: snap.signals ?? prev.signals,
        research_evaluated_at: snap.research_evaluated_at ?? prev.research_evaluated_at,
        regime: snap.regime ?? prev.regime,
      })
    }
    return
  }

  store.setSnapshot(snap)
  store.setError(snap.error ?? null)
}

export function useMarketFeed() {
  const timeframe = useMarketStore((s) => s.timeframe)
  const setSnapshot = useMarketStore((s) => s.setSnapshot)
  const setLoading = useMarketStore((s) => s.setLoading)
  const setError = useMarketStore((s) => s.setError)
  const setWsConnected = useMarketStore((s) => s.setWsConnected)
  const setLastWsMessageAt = useMarketStore((s) => s.setLastWsMessageAt)
  const setAiStatus = useMarketStore((s) => s.setAiStatus)
  const setAiSettings = useMarketStore((s) => s.setAiSettings)
  const pushAlert = useMarketStore((s) => s.pushAlert)
  const alertPrefs = useMarketStore((s) => s.alertPrefs)
  const wsRef = useRef<WebSocket | null>(null)
  const retryRef = useRef(0)
  const tfRef = useRef(timeframe)

  useEffect(() => {
    tfRef.current = timeframe
  }, [timeframe])

  useEffect(() => {
    let cancelled = false
    const load = async (tf: Timeframe) => {
      setLoading(true)
      try {
        const snap = await fetchSnapshot(tf)
        if (!cancelled) {
          setSnapshot(snap)
          setError(snap.error ?? null)
        }
      } catch (e) {
        if (!cancelled) {
          setError(e instanceof Error ? e.message : 'Failed to load market data')
          setSnapshot(null)
          if (alertPrefs.provider) {
            pushAlert({
              id: `provider-fail-${Date.now()}`,
              category: 'provider',
              title: 'Market data unavailable',
              detail: e instanceof Error ? e.message : 'snapshot failed',
              at: new Date().toISOString(),
            })
          }
        }
      } finally {
        if (!cancelled) setLoading(false)
      }
    }
    void load(timeframe)
    void refreshResearch()
    void fetchAiStatus()
      .then((s) => {
        setAiStatus(s)
        if (!s.connected && alertPrefs.ollama) {
          pushAlert({
            id: 'ollama-down',
            category: 'ollama',
            title: 'Ollama unavailable',
            detail: s.message || 'Ollama not connected',
            at: new Date().toISOString(),
          })
        }
      })
      .catch(() => setAiStatus(null))
    void fetchAiSettings().then(setAiSettings).catch(() => setAiSettings(null))
    return () => {
      cancelled = true
    }
  }, [
    timeframe,
    setSnapshot,
    setLoading,
    setError,
    setAiStatus,
    setAiSettings,
    pushAlert,
    alertPrefs.provider,
    alertPrefs.ollama,
  ])

  useEffect(() => {
    let closed = false
    let timer: number | undefined
    let researchTimer: number | undefined

    const connect = () => {
      if (closed) return
      const ws = new WebSocket(wsUrl())
      wsRef.current = ws
      ws.onopen = () => {
        retryRef.current = 0
        setWsConnected(true)
        ws.send(JSON.stringify({ type: 'set_timeframe', timeframe: tfRef.current }))
        if (alertPrefs.provider) {
          pushAlert({
            id: `ws-up-${Date.now()}`,
            category: 'provider',
            title: 'WebSocket connected',
            detail: 'Market feed session established',
            at: new Date().toISOString(),
          })
        }
        // One REST sync after reconnect — not on every message
        void fetchSnapshot(tfRef.current).then(setSnapshot).catch(() => undefined)
        void refreshResearch()
      }
      ws.onclose = () => {
        setWsConnected(false)
        if (!closed && alertPrefs.provider) {
          pushAlert({
            id: `ws-down-${Date.now()}`,
            category: 'provider',
            title: 'WebSocket disconnected',
            detail: 'Reconnecting…',
            at: new Date().toISOString(),
          })
        }
        const delay = Math.min(30_000, 1000 * 2 ** retryRef.current)
        retryRef.current += 1
        timer = window.setTimeout(connect, delay)
      }
      ws.onerror = () => {
        ws.close()
      }
      ws.onmessage = (ev) => {
        setLastWsMessageAt(new Date().toISOString())
        try {
          const msg = JSON.parse(ev.data as string) as {
            type?: string
            payload?: unknown
            revision?: number
          }
          if (
            msg.type === 'market.snapshot' ||
            msg.type === 'market.update' ||
            msg.type === 'snapshot'
          ) {
            applySnapshot(msg.payload ?? msg, true)
          } else if (
            msg.type === 'research.update' ||
            msg.type === 'decision.update' ||
            msg.type === 'research.event'
          ) {
            void refreshResearch()
          } else if (msg.type?.startsWith('companion.')) {
            window.dispatchEvent(
              new MessageEvent('optiondesk-ws', { data: JSON.stringify(msg) }),
            )
          } else if (msg.type === 'ai.agent.progress') {
            const p = msg.payload as
              | {
                  run_id?: string
                  role?: string
                  status?: string
                  detail?: string | null
                  at?: string
                }
              | undefined
            if (p?.run_id && p.role && p.status) {
              useMarketStore.getState().applyAiProgress({
                run_id: p.run_id,
                role: p.role,
                status: p.status,
                detail: p.detail,
                at: p.at,
              })
            }
          } else if (msg.type === 'signal.lifecycle') {
            const p = msg.payload as Record<string, unknown> | undefined
            const sid = String(p?.signal_id ?? p?.id ?? Date.now())
            const state = String(p?.state ?? p?.lifecycle ?? 'updated')
            if (alertPrefs.signalConfirmed || alertPrefs.signalInvalidated) {
              pushAlert({
                id: `sig-${sid}-${state}`,
                category: 'signal',
                title: `Signal ${state}`,
                detail: String(p?.explanation ?? sid),
                at: new Date().toISOString(),
              })
            }
            void refreshResearch()
          }
        } catch {
          /* ignore malformed */
        }
      }
    }

    connect()
    researchTimer = window.setInterval(() => void refreshResearch(), 20_000)

    return () => {
      closed = true
      if (timer) window.clearTimeout(timer)
      if (researchTimer) window.clearInterval(researchTimer)
      wsRef.current?.close()
    }
  }, [
    timeframe,
    setSnapshot,
    setWsConnected,
    setLastWsMessageAt,
    pushAlert,
    alertPrefs.provider,
    alertPrefs.signalConfirmed,
    alertPrefs.signalInvalidated,
  ])

  // Notify server of chart TF changes without tearing down the socket
  useEffect(() => {
    const ws = wsRef.current
    if (ws && ws.readyState === WebSocket.OPEN) {
      ws.send(JSON.stringify({ type: 'set_timeframe', timeframe }))
    }
  }, [timeframe])
}
