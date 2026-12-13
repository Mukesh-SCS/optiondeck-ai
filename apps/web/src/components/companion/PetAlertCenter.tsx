import { useState } from 'react'
import { acknowledgeCompanionAlert } from '../../lib/api'
import type { CompanionAlert } from './types'

export function PetAlertCenter({ alerts, onAck }: { alerts: CompanionAlert[]; onAck: (id: string) => void }) {
  const [failed, setFailed] = useState('')
  const dismiss = async (id: string) => {
    try {
      const result = await acknowledgeCompanionAlert(id)
      if (!result.ok) throw new Error()
      onAck(id)
    } catch { setFailed(id) }
  }
  return (
    <div className="dash-inbox" aria-live="polite">
      {!alerts.length && <p>No unread alerts</p>}
      {alerts.map(a => (
        <article key={a.alert_id} className={`dash-alert-card ${a.severity}`}>
          <div className="dash-meta">
            <span>{a.category === 'news' ? 'Market news' : a.research_state.replaceAll('_', ' ')}</span>
            <time dateTime={a.trigger_timestamp}>{new Date(a.trigger_timestamp).toLocaleString()}</time>
          </div>
          <strong>{a.title}</strong>
          <p>{a.body}</p>
          {a.category !== 'news' && <p className="dash-meta">{a.symbol} · {a.data_quality} · Research only</p>}
          <details>
            <summary>Evidence</summary>
            {a.supporting_evidence.map((s, i) => <p key={i}>{s}</p>)}
            {a.invalidation_condition && <p>{a.invalidation_condition}</p>}
            <p>{a.explanation}</p>
            {a.plan_expires_at && (
              <p className="dash-meta">Plan expires {new Date(a.plan_expires_at).toLocaleString()}</p>
            )}
            {a.source_url?.startsWith('https://') && (
              <p>
                <a href={a.source_url} target="_blank" rel="noreferrer noopener">
                  Source
                </a>
              </p>
            )}
          </details>
          <button onClick={() => void dismiss(a.alert_id)}>Dismiss</button>
          {failed === a.alert_id && <p role="alert">Could not dismiss. Try again.</p>}
        </article>
      ))}
    </div>
  )
}
