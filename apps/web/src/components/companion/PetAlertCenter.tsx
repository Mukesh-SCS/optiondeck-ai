import { acknowledgeCompanionAlert } from '../../lib/api'
import type { CompanionAlert } from './types'

export function PetAlertCenter({
  alerts,
  onAck,
}: {
  alerts: CompanionAlert[]
  onAck: (id: string) => void
}) {
  const open = alerts.filter((a) => !a.acknowledged).slice(0, 4)
  if (open.length === 0) return null

  return (
    <div className="dash-alert-panel" aria-live="polite">
      {open.map((a) => (
        <div key={a.alert_id} className={`dash-alert-card ${a.severity}`}>
          <div className="flex items-start justify-between gap-2">
            <strong className="text-[12px]">{a.title}</strong>
            <button
              type="button"
              className="text-[10px] text-[var(--muted)]"
              onClick={() => {
                void acknowledgeCompanionAlert(a.alert_id).then(() => onAck(a.alert_id))
              }}
            >
              Dismiss
            </button>
          </div>
          <p className="mt-1 text-[var(--muted)]">{a.body}</p>
          <p className="mt-1 text-[10px] text-[var(--muted)]">
            {a.symbol} · {a.research_state} · data {a.data_quality}
            {!a.live_options_eligible ? ' · live options blocked' : ''}
          </p>
        </div>
      ))}
    </div>
  )
}
