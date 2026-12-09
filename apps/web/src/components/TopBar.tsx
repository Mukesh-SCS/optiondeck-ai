import { Activity, Settings, Wifi, WifiOff } from 'lucide-react'
import { useMarketStore } from '../store/marketStore'
import type { DataState, Timeframe } from '../types'

const TFS: Timeframe[] = ['1m', '5m', '15m', '30m', '1h', '1d']

function stateColor(state?: DataState | string | null) {
  switch (state) {
    case 'LIVE':
      return 'text-[var(--green)]'
    case 'DELAYED':
    case 'HISTORICAL':
      return 'text-[var(--amber)]'
    case 'STALE':
    case 'UNAVAILABLE':
    case 'SIMULATED':
      return 'text-[var(--red)]'
    default:
      return 'text-[var(--muted)]'
  }
}

export function TopBar() {
  const snapshot = useMarketStore((s) => s.snapshot)
  const timeframe = useMarketStore((s) => s.timeframe)
  const setTimeframe = useMarketStore((s) => s.setTimeframe)
  const wsConnected = useMarketStore((s) => s.wsConnected)
  const aiStatus = useMarketStore((s) => s.aiStatus)
  const setNav = useMarketStore((s) => s.setNav)
  const quote = snapshot?.quote
  const price = quote?.price
  const chg = quote?.change_percent
  const up = (chg ?? 0) >= 0
  const state = snapshot?.provenance?.state

  return (
    <header className="flex h-12 shrink-0 items-center gap-4 border-b border-[var(--border)] bg-[var(--bg-panel)] px-3">
      <div className="flex items-center gap-2">
        <Activity className="h-4 w-4 text-[var(--accent)]" />
        <span className="text-sm font-semibold tracking-wide">OptionDesk AI</span>
      </div>
      <div className="flex items-center gap-2 rounded border border-[var(--border)] bg-[var(--bg)] px-2 py-1">
        <span className="font-semibold">{snapshot?.symbol ?? 'SPY'}</span>
      </div>
      <div className="flex items-baseline gap-2">
        <span className="text-lg font-semibold tabular-nums">
          {price != null ? price.toFixed(2) : '—'}
        </span>
        <span className={`tabular-nums ${up ? 'text-[var(--green)]' : 'text-[var(--red)]'}`}>
          {chg != null ? `${up ? '+' : ''}${chg.toFixed(2)}%` : ''}
        </span>
      </div>
      <div className="flex items-center gap-1">
        {TFS.map((tf) => (
          <button
            key={tf}
            type="button"
            onClick={() => setTimeframe(tf)}
            className={`rounded px-2 py-1 text-xs ${
              timeframe === tf
                ? 'bg-[var(--accent)] text-white'
                : 'text-[var(--muted)] hover:bg-[var(--bg-elevated)]'
            }`}
          >
            {tf}
          </button>
        ))}
      </div>
      <div className="ml-auto flex items-center gap-3 text-xs text-[var(--muted)]">
        <span>
          Session:{' '}
          <span className="text-[var(--text)]">{snapshot?.status?.session ?? '—'}</span>
        </span>
        <span className={stateColor(state)}>
          {state ?? '…'} · {snapshot?.provenance?.source ?? '—'}
        </span>
        <span title="WebSocket">
          {wsConnected ? (
            <Wifi className="inline h-3.5 w-3.5 text-[var(--green)]" />
          ) : (
            <WifiOff className="inline h-3.5 w-3.5 text-[var(--red)]" />
          )}
        </span>
        <span title="Ollama">
          Ollama:{' '}
          <span className={aiStatus?.connected ? 'text-[var(--green)]' : 'text-[var(--red)]'}>
            {aiStatus?.connected ? 'up' : 'down'}
          </span>
        </span>
        <span className="max-w-[180px] truncate" title={snapshot?.last_successful_update ?? ''}>
          Updated:{' '}
          {snapshot?.last_successful_update
            ? new Date(snapshot.last_successful_update).toLocaleTimeString()
            : '—'}
        </span>
        <button
          type="button"
          className="rounded p-1 hover:bg-[var(--bg-elevated)]"
          onClick={() => setNav('settings')}
          aria-label="Settings"
        >
          <Settings className="h-4 w-4" />
        </button>
      </div>
    </header>
  )
}
