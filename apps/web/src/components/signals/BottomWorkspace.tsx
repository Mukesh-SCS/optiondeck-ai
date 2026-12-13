import { useMemo, useState, type MouseEvent as ReactMouseEvent } from 'react'
import { useMarketStore, type BottomTab } from '../../store/marketStore'
import { cn } from '../../utils/cn'
import { formatDurationSeconds } from '../../utils/format'

const TABS: Array<{ id: BottomTab; label: string }> = [
  { id: 'signals', label: 'Signal history' },
  { id: 'lifecycle', label: 'Lifecycle' },
  { id: 'plans', label: 'Plans' },
  { id: 'provider', label: 'Provider' },
  { id: 'logs', label: 'Logs' },
  { id: 'alerts', label: 'Alerts' },
]

export function BottomWorkspace() {
  const height = useMarketStore((s) => s.bottomHeight)
  const setBottomHeight = useMarketStore((s) => s.setBottomHeight)
  const tab = useMarketStore((s) => s.bottomTab)
  const setBottomTab = useMarketStore((s) => s.setBottomTab)
  const history = useMarketStore((s) => s.signalHistory)
  const snapshot = useMarketStore((s) => s.snapshot)
  const plans = useMarketStore((s) => s.plans)
  const alerts = useMarketStore((s) => s.alerts)
  const markAlertRead = useMarketStore((s) => s.markAlertRead)
  const clearAlerts = useMarketStore((s) => s.clearAlerts)
  const setSelectedSignalId = useMarketStore((s) => s.setSelectedSignalId)
  const selectedSignalId = useMarketStore((s) => s.selectedSignalId)
  const lastWsMessageAt = useMarketStore((s) => s.lastWsMessageAt)
  const error = useMarketStore((s) => s.error)
  const [q, setQ] = useState('')
  const [dir, setDir] = useState('ALL')
  const [stateF, setStateF] = useState('ALL')

  const filtered = useMemo(() => {
    return history.filter((row) => {
      const text = JSON.stringify(row).toLowerCase()
      if (q && !text.includes(q.toLowerCase())) return false
      if (dir !== 'ALL' && !String(row.direction ?? '').toUpperCase().includes(dir)) return false
      if (
        stateF !== 'ALL' &&
        !String(row.lifecycle ?? row.state ?? '')
          .toUpperCase()
          .includes(stateF)
      )
        return false
      return true
    })
  }, [history, q, dir, stateF])

  const onResizeStart = (e: ReactMouseEvent) => {
    e.preventDefault()
    const startY = e.clientY
    const startH = height
    const onMove = (ev: MouseEvent) => {
      setBottomHeight(startH + (startY - ev.clientY))
    }
    const onUp = () => {
      window.removeEventListener('mousemove', onMove)
      window.removeEventListener('mouseup', onUp)
    }
    window.addEventListener('mousemove', onMove)
    window.addEventListener('mouseup', onUp)
  }

  return (
    <footer
      className="relative shrink-0 border-t border-[var(--border)] bg-[var(--bg-panel)]"
      style={{ height }}
    >
      <div
        className="absolute inset-x-0 -top-1 h-2 cursor-ns-resize"
        onMouseDown={onResizeStart}
        role="separator"
        aria-orientation="horizontal"
      />
      <div className="flex h-8 items-center gap-1 border-b border-[var(--border)] px-2 text-[13px]">
        {TABS.map((t) => (
          <button
            key={t.id}
            type="button"
            onClick={() => setBottomTab(t.id)}
            className={cn(
              'rounded px-2 py-1',
              tab === t.id
                ? 'bg-[var(--bg-elevated)] text-[var(--text)]'
                : 'text-[var(--muted)] hover:bg-[var(--bg)]',
            )}
          >
            {t.label}
            {t.id === 'alerts' && alerts.filter((a) => !a.read).length > 0
              ? ` (${alerts.filter((a) => !a.read).length})`
              : ''}
          </button>
        ))}
      </div>
      <div className="h-[calc(100%-2rem)] overflow-auto p-2 text-[13px]">
        {tab === 'signals' && (
          <>
            <div className="mb-2 flex flex-wrap gap-2">
              <input
                value={q}
                onChange={(e) => setQ(e.target.value)}
                placeholder="Search signals…"
                className="rounded border border-[var(--border)] bg-[var(--bg)] px-2 py-1"
              />
              <select
                value={dir}
                onChange={(e) => setDir(e.target.value)}
                className="rounded border border-[var(--border)] bg-[var(--bg)] px-2 py-1"
              >
                <option value="ALL">All directions</option>
                <option value="BULL">Bullish</option>
                <option value="BEAR">Bearish</option>
              </select>
              <select
                value={stateF}
                onChange={(e) => setStateF(e.target.value)}
                className="rounded border border-[var(--border)] bg-[var(--bg)] px-2 py-1"
              >
                <option value="ALL">All states</option>
                <option value="CONFIRM">Confirmed</option>
                <option value="DEVELOP">Developing</option>
                <option value="INVALID">Invalidated</option>
                <option value="EXPIR">Expired</option>
              </select>
            </div>
            <table className="w-full border-collapse text-left">
              <thead className="text-[var(--muted)]">
                <tr>
                  <th className="p-1">Trigger</th>
                  <th className="p-1">Strategy</th>
                  <th className="p-1">Dir</th>
                  <th className="p-1">State</th>
                  <th className="p-1">Entry</th>
                  <th className="p-1">Inv</th>
                  <th className="p-1">Quality</th>
                  <th className="p-1">ID</th>
                </tr>
              </thead>
              <tbody>
                {filtered.map((row) => {
                  const id = String(row.signal_id ?? row.id ?? '')
                  return (
                    <tr
                      key={id || JSON.stringify(row).slice(0, 40)}
                      className={cn(
                        'cursor-pointer border-t border-[var(--border)] hover:bg-[var(--bg-elevated)]',
                        selectedSignalId === id && 'bg-[var(--bg-elevated)]',
                      )}
                      onClick={() => setSelectedSignalId(id || null)}
                    >
                      <td className="p-1 tabular-nums">
                        {String(row.trigger_candle_time ?? row.trigger_timestamp ?? '—')}
                      </td>
                      <td className="p-1">{String(row.strategy_id ?? row.strategy ?? '—')}</td>
                      <td className="p-1">{String(row.direction ?? '—')}</td>
                      <td className="p-1">{String(row.lifecycle ?? row.state ?? '—')}</td>
                      <td className="p-1 tabular-nums">
                        {fmt(row.reference_entry_price ?? row.entry)}
                      </td>
                      <td className="p-1 tabular-nums">
                        {fmt(row.structural_invalidation ?? row.invalidation)}
                      </td>
                      <td className="p-1">{String(row.data_quality ?? row.data_provenance ?? '—')}</td>
                      <td className="p-1 font-mono text-[12px]">{id.slice(0, 12)}</td>
                    </tr>
                  )
                })}
              </tbody>
            </table>
            {filtered.length === 0 && (
              <p className="text-[var(--muted)]">No persisted signals yet.</p>
            )}
          </>
        )}

        {tab === 'lifecycle' && (
          <div className="space-y-1">
            {(snapshot?.signals as unknown as Record<string, unknown>[] | undefined)?.map(
              (s, i) => (
                <div key={String(s.signal_id ?? i)} className="flex gap-2">
                  <span className="text-[var(--amber)]">{String(s.lifecycle ?? s.state)}</span>
                  <span>{String(s.strategy_id ?? s.strategy ?? '')}</span>
                  <span className="text-[var(--muted)]">{String(s.signal_id ?? '')}</span>
                </div>
              ),
            ) ?? <p className="text-[var(--muted)]">No active lifecycle events</p>}
          </div>
        )}

        {tab === 'plans' && (
          <div className="space-y-2">
            {((plans?.plans as Record<string, unknown>[]) ?? []).map((p) => (
              <div key={String(p.plan_id)} className="rounded border border-[var(--border)] p-2">
                <div className="font-medium">
                  {String(p.direction)} · {String(p.strategy_id)}
                </div>
                <div className="text-[var(--muted)]">
                  Entry {fmt(p.reference_entry_price)} · Inv {fmt(p.structural_invalidation)} ·
                  Targets{' '}
                  {Array.isArray(p.hypothetical_targets)
                    ? (p.hypothetical_targets as number[]).map(fmt).join(', ')
                    : '—'}
                </div>
                <div className="text-[12px] text-[var(--muted)]">
                  Trigger {String(p.trigger_timestamp)} · Exp {String(p.plan_expiration)}
                </div>
              </div>
            ))}
            {!((plans?.plans as unknown[]) ?? []).length && (
              <p className="text-[var(--muted)]">No research plans</p>
            )}
          </div>
        )}

        {tab === 'provider' && (
          <div className="space-y-1 text-[var(--muted)]">
            <div>Source: {snapshot?.provenance?.source ?? '—'}</div>
            <div>State: {snapshot?.provenance?.state ?? '—'}</div>
            <div>Health: {snapshot?.provenance?.provider_health ?? '—'}</div>
            <div>Retrieved: {snapshot?.provenance?.retrieved_at ?? '—'}</div>
            <div>Exchange: {String(snapshot?.provenance?.exchange_timestamp ?? '—')}</div>
            <div>
              Age: {formatDurationSeconds(snapshot?.provenance?.data_age_seconds)}
            </div>
            {(snapshot?.provenance?.warnings ?? []).map((w) => (
              <div key={w} className="text-[var(--amber)]">
                {w}
              </div>
            ))}
            <p className="mt-2 text-[12px]">
              Yahoo Finance is unofficial and may be delayed. WebSocket delivery does not imply
              real-time exchange data.
            </p>
          </div>
        )}

        {tab === 'logs' && (
          <div className="space-y-1 font-mono text-[12px] text-[var(--muted)]">
            <div>WS last: {lastWsMessageAt ?? '—'}</div>
            <div>Candles: {snapshot?.candles?.length ?? 0}</div>
            <div>Error: {error ?? 'none'}</div>
            <div>Live allowed: {String(snapshot?.live_allowed)}</div>
            <div>{snapshot?.reason}</div>
          </div>
        )}

        {tab === 'alerts' && (
          <div>
            <div className="mb-2 flex justify-end">
              <button
                type="button"
                className="text-[var(--accent)]"
                onClick={() => clearAlerts()}
              >
                Clear
              </button>
            </div>
            {alerts.map((a) => (
              <button
                key={a.id}
                type="button"
                className={cn(
                  'mb-1 flex w-full gap-2 rounded border border-[var(--border)] px-2 py-1 text-left',
                  !a.read && 'bg-[var(--bg-elevated)]',
                )}
                onClick={() => markAlertRead(a.id)}
              >
                <span className="text-[var(--amber)]">{a.category}</span>
                <span className="font-medium">{a.title}</span>
                <span className="text-[var(--muted)]">{a.detail}</span>
                <span className="ml-auto text-[12px] text-[var(--muted)]">
                  {new Date(a.at).toLocaleTimeString()}
                </span>
              </button>
            ))}
            {alerts.length === 0 && <p className="text-[var(--muted)]">No alerts</p>}
          </div>
        )}
      </div>
    </footer>
  )
}

function fmt(v: unknown) {
  const n = typeof v === 'number' ? v : Number(v)
  return Number.isFinite(n) ? n.toFixed(2) : '—'
}
