import { AiSettingsPanel } from './components/AiSettingsPanel'
import { ErrorBoundary } from './components/ErrorBoundary'
import { PriceChart } from './components/PriceChart'
import { RightPanel } from './components/RightPanel'
import { Sidebar } from './components/Sidebar'
import { TopBar } from './components/TopBar'
import { useMarketFeed } from './hooks/useMarketFeed'
import { useMarketStore } from './store/marketStore'

function Placeholder({ title, note }: { title: string; note: string }) {
  return (
    <div className="flex h-full items-center justify-center p-8 text-center">
      <div>
        <h1 className="text-lg font-semibold">{title}</h1>
        <p className="mt-2 max-w-md text-sm text-[var(--muted)]">{note}</p>
      </div>
    </div>
  )
}

export default function App() {
  useMarketFeed()
  const nav = useMarketStore((s) => s.nav)
  const loading = useMarketStore((s) => s.loading)
  const error = useMarketStore((s) => s.error)
  const snapshot = useMarketStore((s) => s.snapshot)

  return (
    <ErrorBoundary>
    <div className="flex h-full flex-col">
      <TopBar />
      <div className="flex min-h-0 flex-1">
        <Sidebar />
        <main className="flex min-w-0 flex-1 flex-col">
          {nav === 'terminal' && (
            <>
              <div className="flex items-center justify-between border-b border-[var(--border)] px-3 py-1 text-[11px] text-[var(--muted)]">
                <span>
                  {loading
                    ? 'Loading market data…'
                    : error
                      ? `Error: ${error}`
                      : `${snapshot?.candles?.length ?? 0} candles · ${snapshot?.provenance?.state ?? '—'}`}
                </span>
                <span>Zoom/pan on chart · crosshair enabled · backend-polled Yahoo feed</span>
              </div>
              <div className="relative min-h-0 flex-1">
                <ErrorBoundary>
                  <PriceChart />
                </ErrorBoundary>
              </div>
              <footer className="h-28 shrink-0 overflow-auto border-t border-[var(--border)] bg-[var(--bg-panel)] p-2 text-[11px]">
                <div className="mb-1 font-medium text-[var(--muted)]">Signals / activity</div>
                <div className="space-y-1">
                  {(snapshot?.signals ?? []).map((s) => (
                    <div key={s.id} className="flex gap-2">
                      <span className="text-[var(--amber)]">{s.state}</span>
                      <span>{s.explanation}</span>
                      <span className="text-[var(--muted)]">
                        live_rec={String(s.live_recommendation)}
                      </span>
                    </div>
                  ))}
                  {(snapshot?.provenance?.warnings ?? []).slice(0, 2).map((w) => (
                    <div key={w} className="text-[var(--amber)]">
                      {w}
                    </div>
                  ))}
                </div>
              </footer>
            </>
          )}
          {nav === 'settings' && <AiSettingsPanel />}
          {nav === 'ai' && <AiSettingsPanel />}
          {nav === 'options' && (
            <Placeholder
              title="Options Chain"
              note="Not available without a reliable API-key-free options provider. Live CALL/PUT recommendations remain blocked."
            />
          )}
          {nav === 'news' && (
            <Placeholder title="Market News" note="News ingestion is planned for a later milestone." />
          )}
          {nav === 'positions' && (
            <Placeholder title="Positions" note="Paper trading persistence comes in Phase 5." />
          )}
          {nav === 'timemachine' && (
            <Placeholder title="Time Machine" note="Historical replay comes in Phase 6." />
          )}
          {nav === 'strategies' && (
            <Placeholder
              title="Strategy Lab"
              note="Current deterministic setups appear in the terminal right panel."
            />
          )}
          {nav === 'journal' && (
            <Placeholder title="Trading Journal" note="Manual Robinhood journaling comes in Phase 5." />
          )}
        </main>
        {nav === 'terminal' && <RightPanel />}
      </div>
    </div>
    </ErrorBoundary>
  )
}
