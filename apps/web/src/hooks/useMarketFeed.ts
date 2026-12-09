import { useEffect, useRef } from 'react'
import { fetchAiSettings, fetchAiStatus, fetchSnapshot } from '../lib/api'
import { useMarketStore } from '../store/marketStore'
import type { MarketSnapshotResponse, Timeframe } from '../types'

function wsUrl() {
  const proto = window.location.protocol === 'https:' ? 'wss' : 'ws'
  const host = window.location.host
  return `${proto}://${host}/ws/market`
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
  const wsRef = useRef<WebSocket | null>(null)
  const retryRef = useRef(0)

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
        }
      } finally {
        if (!cancelled) setLoading(false)
      }
    }
    void load(timeframe)
    void fetchAiStatus().then(setAiStatus).catch(() => setAiStatus(null))
    void fetchAiSettings().then(setAiSettings).catch(() => setAiSettings(null))
    return () => {
      cancelled = true
    }
  }, [timeframe, setSnapshot, setLoading, setError, setAiStatus, setAiSettings])

  useEffect(() => {
    let closed = false
    let timer: number | undefined

    const connect = () => {
      if (closed) return
      const ws = new WebSocket(wsUrl())
      wsRef.current = ws
      ws.onopen = () => {
        retryRef.current = 0
        setWsConnected(true)
        ws.send(JSON.stringify({ type: 'set_timeframe', timeframe }))
      }
      ws.onclose = () => {
        setWsConnected(false)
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
          }
          if (msg.type === 'market.snapshot') {
            const payload = msg.payload as
              | MarketSnapshotResponse
              | { snapshot: MarketSnapshotResponse; indicators?: unknown }
            if (payload && 'snapshot' in payload && payload.snapshot) {
              const snap = {
                ...payload.snapshot,
                indicators:
                  (payload as { indicators?: MarketSnapshotResponse['indicators'] })
                    .indicators ?? payload.snapshot.indicators,
              }
              // Re-fetch full enriched snapshot so strategies/indicators stay consistent
              void fetchSnapshot(useMarketStore.getState().timeframe).then(setSnapshot)
              void snap
            } else if (payload && 'candles' in (payload as object)) {
              setSnapshot(payload as MarketSnapshotResponse)
              void fetchSnapshot(useMarketStore.getState().timeframe).then(setSnapshot)
            }
          }
        } catch {
          // ignore malformed
        }
      }
    }

    connect()
    return () => {
      closed = true
      if (timer) window.clearTimeout(timer)
      wsRef.current?.close()
    }
  }, [timeframe, setSnapshot, setWsConnected, setLastWsMessageAt])
}
