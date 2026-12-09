import { analyzeMarket } from '../lib/api'
import { useMarketStore } from '../store/marketStore'

export function RightPanel() {
  const snapshot = useMarketStore((s) => s.snapshot)
  const overlays = useMarketStore((s) => s.overlays)
  const toggleOverlay = useMarketStore((s) => s.toggleOverlay)
  const aiAnalysis = useMarketStore((s) => s.aiAnalysis)
  const aiBusy = useMarketStore((s) => s.aiBusy)
  const setAiAnalysis = useMarketStore((s) => s.setAiAnalysis)
  const setAiBusy = useMarketStore((s) => s.setAiBusy)
  const ind = snapshot?.indicators

  const runAi = async () => {
    setAiBusy(true)
    try {
      const res = await analyzeMarket()
      setAiAnalysis(res)
    } catch (e) {
      setAiAnalysis({
        ok: false,
        error: e instanceof Error ? e.message : 'AI request failed',
        decision: 'BLOCKED',
      })
    } finally {
      setAiBusy(false)
    }
  }

  return (
    <aside className="flex w-80 shrink-0 flex-col gap-3 overflow-y-auto border-l border-[var(--border)] bg-[var(--bg-panel)] p-3">
      <section>
        <h2 className="mb-1 text-[11px] uppercase tracking-wider text-[var(--muted)]">
          Market regime
        </h2>
        <div className="text-sm font-medium">{snapshot?.regime ?? '—'}</div>
        <p className="mt-1 text-[11px] text-[var(--amber)]">
          {snapshot?.reason ?? 'Live options recommendations blocked without verified quotes.'}
        </p>
      </section>

      <section>
        <h2 className="mb-1 text-[11px] uppercase tracking-wider text-[var(--muted)]">
          Indicators
        </h2>
        <div className="grid grid-cols-2 gap-x-3 gap-y-1 text-xs tabular-nums">
          <div>EMA9 {fmt(ind?.ema9)}</div>
          <div>EMA21 {fmt(ind?.ema21)}</div>
          <div>EMA50 {fmt(ind?.ema50)}</div>
          <div>VWAP {fmt(ind?.vwap)}</div>
          <div>RSI14 {fmt(ind?.rsi14)}</div>
          <div>ATR14 {fmt(ind?.atr14)}</div>
          <div className="col-span-2">
            MACD {ind?.macd ? `${ind.macd.macd.toFixed(3)} / ${ind.macd.signal.toFixed(3)}` : '—'}
          </div>
        </div>
      </section>

      <section>
        <h2 className="mb-1 text-[11px] uppercase tracking-wider text-[var(--muted)]">
          Overlay toggles
        </h2>
        <div className="flex flex-wrap gap-1">
          {(Object.keys(overlays) as Array<keyof typeof overlays>).map((k) => (
            <button
              key={k}
              type="button"
              onClick={() => toggleOverlay(k)}
              className={`rounded border px-2 py-0.5 text-[11px] ${
                overlays[k]
                  ? 'border-[var(--accent)] text-[var(--text)]'
                  : 'border-[var(--border)] text-[var(--muted)]'
              }`}
            >
              {k}
            </button>
          ))}
        </div>
      </section>

      <section>
        <h2 className="mb-1 text-[11px] uppercase tracking-wider text-[var(--muted)]">
          Research setups
        </h2>
        <div className="space-y-2">
          {(snapshot?.strategies ?? []).length === 0 && (
            <p className="text-xs text-[var(--muted)]">No setups / waiting for data</p>
          )}
          {(snapshot?.strategies ?? []).map((s) => (
            <div key={s.id} className="rounded border border-[var(--border)] bg-[var(--bg)] p-2">
              <div className="flex justify-between text-xs">
                <span className="font-medium">{s.strategy}</span>
                <span
                  className={
                    s.direction === 'BULLISH'
                      ? 'text-[var(--green)]'
                      : s.direction === 'BEARISH'
                        ? 'text-[var(--red)]'
                        : 'text-[var(--muted)]'
                  }
                >
                  {s.direction}
                </span>
              </div>
              <ul className="mt-1 list-inside list-disc text-[11px] text-[var(--muted)]">
                {s.evidence.slice(0, 2).map((e) => (
                  <li key={e}>{e}</li>
                ))}
              </ul>
              <p className="mt-1 text-[10px] text-[var(--amber)]">
                Invalidation: {s.invalidation}
              </p>
              <p className="text-[10px] text-[var(--muted)]">{s.note}</p>
            </div>
          ))}
        </div>
      </section>

      <section>
        <div className="mb-1 flex items-center justify-between">
          <h2 className="text-[11px] uppercase tracking-wider text-[var(--muted)]">
            AI analysis
          </h2>
          <button
            type="button"
            disabled={aiBusy}
            onClick={() => void runAi()}
            className="rounded bg-[var(--accent)] px-2 py-1 text-[11px] text-white disabled:opacity-50"
          >
            {aiBusy ? 'Running…' : 'Analyze'}
          </button>
        </div>
        <pre className="max-h-48 overflow-auto whitespace-pre-wrap rounded border border-[var(--border)] bg-[var(--bg)] p-2 text-[10px] text-[var(--muted)]">
          {aiAnalysis ? JSON.stringify(aiAnalysis, null, 2) : 'No analysis yet'}
        </pre>
      </section>

      <section>
        <h2 className="mb-1 text-[11px] uppercase tracking-wider text-[var(--muted)]">
          Options
        </h2>
        <p className="text-xs text-[var(--muted)]">
          Options chain unavailable (no reliable key-free provider). CALL/PUT live candidates
          blocked. Underlying research setups only.
        </p>
      </section>
    </aside>
  )
}

function fmt(v?: number | null) {
  return v != null && Number.isFinite(v) ? v.toFixed(2) : '—'
}
