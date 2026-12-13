import { useCallback, useEffect, useState } from 'react'
import { fetchCompanionStatus } from '../../lib/api'
import type { CompanionAlert, CompanionSnapshot } from './types'

const defaultSnap = (): CompanionSnapshot => ({
  enabled: true,
  pet_name: 'Dash',
  physical: 'idle',
  market_intel: 'MARKET_MONITORING',
  bubble: 'Dash is standing by.',
  last_signal_id: null,
  last_event_at: null,
  provider_label: 'unknown',
  data_quality: 'unknown',
  alerts: [],
  resting_x: 0.82,
  resting_y: 0.88,
  size_scale: 1,
  reduced_motion: false,
  display_mode: 'in_app',
})

export function useCompanionEvents() {
  const [snap, setSnap] = useState<CompanionSnapshot>(defaultSnap)
  const [error, setError] = useState<string | null>(null)

  const refresh = useCallback(async () => {
    try {
      const next = await fetchCompanionStatus()
      setSnap((prev) => ({
        ...next,
        resting_x: prev.resting_x,
        resting_y: prev.resting_y,
        physical: prev.physical,
      }))
      setError(null)
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e))
    }
  }, [])

  useEffect(() => {
    void refresh()
    const id = window.setInterval(() => void refresh(), 8000)
    return () => window.clearInterval(id)
  }, [refresh])

  useEffect(() => {
    const onMsg = (ev: MessageEvent) => {
      try {
        const data = JSON.parse(String(ev.data)) as { type?: string; payload?: unknown }
        if (!data.type?.startsWith('companion.')) return
        if (data.type === 'companion.state.changed' && data.payload) {
          const p = data.payload as Partial<CompanionSnapshot>
          // Preserve local roam/drag position and locomotion; sync intel/alerts from server.
          setSnap((prev) => ({
            ...prev,
            ...p,
            resting_x: prev.resting_x,
            resting_y: prev.resting_y,
            physical: prev.physical,
            alerts: (p.alerts as CompanionAlert[]) ?? prev.alerts,
          }))
        }
        if (data.type === 'companion.alert.created') {
          void refresh()
        }
      } catch {
        /* ignore non-json */
      }
    }
    // Reuse the existing market WS by listening at window level if feed posts custom events later.
    window.addEventListener('optiondesk-ws', onMsg as EventListener)
    return () => window.removeEventListener('optiondesk-ws', onMsg as EventListener)
  }, [refresh])

  const ackLocal = (alertId: string) => {
    setSnap((prev) => ({
      ...prev,
      alerts: prev.alerts.map((a) =>
        a.alert_id === alertId ? { ...a, acknowledged: true } : a,
      ),
    }))
  }

  return { snap, error, refresh, ackLocal, setSnap }
}
