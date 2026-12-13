import { useEffect, useState } from 'react'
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

  useEffect(() => {
    let revision = 0
    const refresh = async () => {
      const id = ++revision
      try {
        const next = await fetchCompanionStatus()
        if (id !== revision) return
        setSnap(next)
        setError(null)
      } catch {
        if (id === revision) setError('Feed unavailable')
      }
    }
    function receive(ev: Event) {
      if (!(ev instanceof MessageEvent)) return
      try {
        const { type, payload } = JSON.parse(String(ev.data))
        if (!payload) return
        if (type === 'companion.state.changed') {
          if (Array.isArray(payload.alerts)) {
            revision++
            setError(null)
          }
          setSnap(old => ({ ...old, ...payload }))
        } else if (type === 'companion.alert.created' && payload.alert_id) {
          revision++
          const alert = payload as CompanionAlert
          setSnap(old => ({ ...old, alerts: [alert, ...old.alerts.filter(a => a.alert_id !== alert.alert_id)].slice(0, 32) }))
        } else if (type === 'companion.alert.acknowledged' || type === 'companion.settings.changed') {
          void refresh()
        }
      } catch { /* Ignore malformed messages. */ }
    }
    window.addEventListener('optiondesk-ws', receive)
    void refresh()
    const timer = window.setInterval(refresh, 8000)
    return () => {
      revision++
      window.removeEventListener('optiondesk-ws', receive)
      window.clearInterval(timer)
    }
  }, [])

  const ackLocal = (id: string) => setSnap(old => ({
    ...old, alerts: old.alerts.map(a => a.alert_id === id ? { ...a, acknowledged: true } : a),
  }))
  return { snap, error, ackLocal }
}
