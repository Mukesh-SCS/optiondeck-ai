import { useEffect, useRef, useState } from 'react'
import { ArrowLeftRight, MessageCircle, X } from 'lucide-react'
import './dash.css'
import { DashSprite } from './DashSprite'
import { PetAlertCenter } from './PetAlertCenter'
import { PetChatPanel } from './PetChatPanel'
import { useCompanionEvents } from './useCompanionEvents'
import { visibleAlerts } from '../../utils/dashAlerts'

export function DashPet() {
  const { snap, ackLocal, error } = useCompanionEvents()
  const [side, setSide] = useState(() => localStorage.getItem('dash.side') === 'left' ? 'left' : 'right')
  const [view, setView] = useState<'closed' | 'alerts' | 'chat'>('closed')
  const [popup, setPopup] = useState('')
  const seen = useRef(new Set<string>())
  const button = useRef<HTMLButtonElement>(null)
  const alerts = visibleAlerts(snap.alerts)
  const current = alerts.find(a => a.alert_id === popup)
  const close = () => { setPopup(''); setView('closed'); button.current?.focus() }

  useEffect(() => {
    const reset = () => { localStorage.removeItem('dash.side'); setSide('right') }
    window.addEventListener('dash-reset', reset)
    return () => window.removeEventListener('dash-reset', reset)
  }, [])

  useEffect(() => {
    // Coalesce same-tick state and alert messages before marking the batch seen.
    const timer = window.setTimeout(() => {
      if (!snap.enabled) { setPopup(''); setView('closed'); return }
      const fresh = visibleAlerts(snap.alerts).filter(a => !seen.current.has(a.alert_id))
      seen.current = new Set(snap.alerts.map(a => a.alert_id))
      const latest = fresh.sort((a, b) => Number(a.category === 'risk') - Number(b.category === 'risk')).find(a => {
        const age = Date.now() - Date.parse(a.emitted_at)
        return age >= 0 && age < 60000
      })
      if (latest && view === 'closed') {
        setPopup(old => old && snap.alerts.some(a => a.alert_id === old && !a.acknowledged) && latest.category === 'risk' ? old : latest.alert_id)
      }
    }, 50)
    return () => window.clearTimeout(timer)
  }, [snap.alerts, snap.enabled, view])

  useEffect(() => {
    if (!popup) return
    const timer = window.setTimeout(() => setPopup(''), 16000)
    return () => window.clearTimeout(timer)
  }, [popup])

  if (!snap.enabled) return null
  const expanded = view !== 'closed' || !!current
  const status = error ? 'Feed unavailable' : snap.market_intel.replaceAll('_', ' ').toLowerCase()
  return (
    <aside className={`dash-dock dock-${side} ${snap.reduced_motion ? 'dash-reduced' : ''}`}
      aria-label="Market companion" onKeyDown={e => { if (e.key === 'Escape') close() }}>
      {expanded && (
        <section className="dash-sheet">
          <header>
            <strong>{snap.pet_name}</strong>
            <button onClick={() => { setPopup(''); setView('alerts') }}>Inbox ({alerts.length})</button>
            <button onClick={() => { setPopup(''); setView('chat') }}><MessageCircle size={13}/> Ask</button>
            <button aria-label="Close companion panel" onClick={close}><X size={15}/></button>
          </header>
          <p role="status" className="dash-status">{error ? 'Feed unavailable · last saved alerts' : snap.bubble || status}</p>
          {view === 'chat' ? <PetChatPanel onClose={close} /> :
            <PetAlertCenter alerts={current ? [current] : alerts} onAck={ackLocal} />}
        </section>
      )}
      <div className="dash-controls">
        <button ref={button} className="dash-open" aria-label={`Open ${snap.pet_name}, ${alerts.length} unread alerts`}
          aria-expanded={expanded} title={status}
          onClick={() => expanded ? close() : setView('alerts')}>
          <DashSprite
            physical={
              current?.category === 'news'
                ? 'reading_news'
                : current?.category === 'risk' || snap.market_intel === 'RISK_BLOCKED'
                  ? 'warning'
                  : snap.market_intel === 'ANALYZING'
                    ? 'thinking'
                    : snap.market_intel === 'MARKET_CLOSED' || snap.market_intel === 'SLEEPING'
                      ? 'sleeping'
                      : snap.physical
            }
            reducedMotion={snap.reduced_motion}
            sizeScale={snap.size_scale * 0.8}
            speed={0.45}
          />
          <span>{error ? 'Offline' : snap.pet_name}</span>
          {alerts.length > 0 && <span className="dash-badge">{alerts.length}</span>}
        </button>
        <button title="Switch corner" aria-label="Switch corner" onClick={() => {
          const next = side === 'right' ? 'left' : 'right'
          localStorage.setItem('dash.side', next)
          setSide(next)
        }}><ArrowLeftRight size={15}/></button>
      </div>
    </aside>
  )
}
