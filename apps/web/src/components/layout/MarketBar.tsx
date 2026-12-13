import { Bell, Settings, Wifi, WifiOff } from 'lucide-react'
import { useMarketStore } from '../../store/marketStore'
import type { DataState } from '../../types'
import { formatDurationSeconds, formatNyTime } from '../../utils/format'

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

export function MarketBar() {
  const snapshot = useMarketStore((s) => s.snapshot)
  const wsConnected = useMarketStore((s) => s.wsConnected)
  const aiStatus = useMarketStore((s) => s.aiStatus)
  const setNav = useMarketStore((s) => s.setNav)
  const alerts = useMarketStore((s) => s.alerts)
  const setBottomTab = useMarketStore((s) => s.setBottomTab)
  const strategyTimeframe = useMarketStore((s) => s.strategyTimeframe)
  const timeframe = useMarketStore((s) => s.timeframe)
  const quote = snapshot?.quote
  const price = quote?.price
  const chg = quote?.change_percent
  const abs = quote?.change
  const up = (chg ?? 0) >= 0
  const state = snapshot?.provenance?.state
  const unread = alerts.filter((a) => !a.read).length
  const exchangeTs =
    quote?.exchange_timestamp ??
    snapshot?.provenance?.exchange_timestamp ??
    snapshot?.timestamps?.exchange_data_at
  const retrievedAt =
    snapshot?.provenance?.retrieved_at ??
    snapshot?.timestamps?.provider_retrieved_at ??
    snapshot?.last_successful_update
  const age = snapshot?.provenance?.data_age_seconds
  const session = snapshot?.status?.session
  const isOpen = snapshot?.status?.is_open

  return (
    <header className="flex h-12 shrink-0 items-center gap-3 border-b border-[var(--border)] bg-[var(--bg-panel)] px-3">
      <div className="flex items-center gap-2">
        <img src="/favicon-32.png" alt="" width={22} height={22} className="rounded-sm" />
        <span className="text-[14px] font-semibold tracking-wide">OptionDesk AI</span>
      </div>

      <div className="h-5 w-px bg-[var(--border)]" />

      <div className="flex items-baseline gap-2">
        <span className="text-sm font-semibold">{snapshot?.symbol ?? 'SPY'}</span>
        <span className="text-base font-semibold tabular-nums">
          {price != null ? price.toFixed(2) : '—'}
        </span>
        <span className={`text-xs tabular-nums ${up ? 'text-[var(--green)]' : 'text-[var(--red)]'}`}>
          {abs != null ? `${up ? '+' : ''}${abs.toFixed(2)}` : ''}{' '}
          {chg != null ? `(${up ? '+' : ''}${chg.toFixed(2)}%)` : ''}
        </span>
        {!isOpen && (
          <span className="text-[12px] text-[var(--muted)]">last session</span>
        )}
      </div>

      <div className="hidden items-center gap-3 text-[12px] text-[var(--muted)] xl:flex">
        <span>
          Session:{' '}
          <span className="text-[var(--text)]">
            {session ?? '—'}
            {isOpen === false ? ' (closed)' : ''}
          </span>
        </span>
        <span title="Exchange / market event time (America/New_York)">
          Exch: <span className="text-[var(--text)]">{formatNyTime(exchangeTs)}</span>
        </span>
        <span title="Provider retrieval time (America/New_York)">
          Retr: <span className="text-[var(--text)]">{formatNyTime(retrievedAt)}</span>
        </span>
        <span title={age != null ? `${Math.round(age)} seconds` : undefined}>
          Age: <span className="text-[var(--text)]">{formatDurationSeconds(age)}</span>
        </span>
        <span className={stateColor(state)}>
          {state ?? '…'} · {snapshot?.provenance?.source ?? '—'}
        </span>
        <span title="Chart visual TF vs canonical strategy TF">
          Chart {timeframe} · Strat {strategyTimeframe}
        </span>
      </div>

      <div className="ml-auto flex items-center gap-3 text-xs text-[var(--muted)]">
        <span title="WebSocket" className="flex items-center gap-1">
          {wsConnected ? (
            <Wifi className="h-3.5 w-3.5 text-[var(--green)]" />
          ) : (
            <WifiOff className="h-3.5 w-3.5 text-[var(--red)]" />
          )}
          <span className="hidden sm:inline">{wsConnected ? 'WS' : 'WS off'}</span>
        </span>
        <span title={`${aiStatus?.provider ?? 'ai'} · ${aiStatus?.active_model ?? ''}`}>
          AI:{' '}
          <span className={aiStatus?.connected ? 'text-[var(--green)]' : 'text-[var(--red)]'}>
            {aiStatus?.provider ?? '—'}:{aiStatus?.connected ? 'up' : 'down'}
          </span>
        </span>
        <button
          type="button"
          className="relative rounded p-1 hover:bg-[var(--bg-elevated)]"
          onClick={() => {
            setBottomTab('alerts')
            setNav('terminal')
          }}
          aria-label="Alerts"
        >
          <Bell className="h-4 w-4" />
          {unread > 0 && (
            <span className="absolute -right-0.5 -top-0.5 rounded bg-[var(--amber)] px-1 text-[12px] text-black">
              {unread}
            </span>
          )}
        </button>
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
