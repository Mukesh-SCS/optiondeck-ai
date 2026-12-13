import { lazy, Suspense } from 'react'
import { DashPet } from './components/companion/DashPet'
import { DecisionWorkspace } from './components/decision/DecisionWorkspace'
import { ErrorBoundary } from './components/ErrorBoundary'
import { LeftNav } from './components/layout/LeftNav'
import { MarketBar } from './components/layout/MarketBar'
import { RightResizeHandle } from './components/layout/ResizeHandle'
import { UnavailablePage } from './components/layout/UnavailablePage'
import { BottomWorkspace } from './components/signals/BottomWorkspace'
import { useKeyboardShortcuts } from './hooks/useKeyboardShortcuts'
import { useMarketFeed } from './hooks/useMarketFeed'
import { AiIntelligencePage } from './pages/AiIntelligencePage'
import { MarketNewsPage } from './pages/MarketNewsPage'
import { SettingsPage } from './pages/SettingsPage'
import { useMarketStore } from './store/marketStore'

const TradingChart = lazy(async () => ({
  default: (await import('./components/chart/TradingChart')).TradingChart,
}))

export default function App() {
  useMarketFeed()
  useKeyboardShortcuts()
  const nav = useMarketStore((s) => s.nav)
  const loading = useMarketStore((s) => s.loading)
  const error = useMarketStore((s) => s.error)
  const snapshot = useMarketStore((s) => s.snapshot)

  return (
    <ErrorBoundary>
      <div className="relative flex h-full flex-col">
        <MarketBar />
        <div className="flex min-h-0 flex-1">
          <LeftNav />
          <main className="flex min-w-0 flex-1 flex-col">
            {nav === 'terminal' && (
              <>
                <div className="flex items-center justify-between border-b border-[var(--border)] px-3 py-0.5 text-[12px] text-[var(--muted)]">
                  <span>
                    {loading
                      ? 'Loading market data…'
                      : error
                        ? `Error: ${error}`
                        : `${snapshot?.candles?.length ?? 0} candles · ${snapshot?.provenance?.state ?? '—'} · chart TF independent of strategy`}
                  </span>
                  <span>
                    Research levels marked * are underlying references — not live options advice
                  </span>
                </div>
                <div className="relative min-h-0 flex-1">
                  <ErrorBoundary>
                    <Suspense fallback={<p role="status" className="p-3 text-xs">Loading chart…</p>}>
                      <TradingChart />
                    </Suspense>
                  </ErrorBoundary>
                </div>
                <BottomWorkspace />
              </>
            )}
            {nav === 'settings' && <SettingsPage />}
            {nav === 'ai' && <AiIntelligencePage />}
            {nav === 'news' && <MarketNewsPage />}
            {nav === 'options' && (
              <UnavailablePage
                title="Options Chain"
                milestone="M3+"
                note="Not available without a reliable API-key-free options provider. Live CALL/PUT recommendations remain blocked."
              />
            )}
            {nav === 'positions' && (
              <UnavailablePage
                title="Positions"
                milestone="Phase 5"
                note="Paper ledger scaffold is available via GET /api/positions (empty, options_quotes_verified=false). Live CALL/PUT contract alerts stay disabled until a verified options feed exists. Interface reserved."
              />
            )}
            {nav === 'timemachine' && (
              <UnavailablePage
                title="Time Machine"
                milestone="M2-E"
                note="Historical replay is planned for M2-E."
              />
            )}
            {nav === 'strategies' && (
              <UnavailablePage
                title="Strategy Lab"
                milestone="Later"
                note="Canonical setups appear in the Trading Terminal decision workspace. Lab editing is deferred."
              />
            )}
            {nav === 'journal' && (
              <UnavailablePage
                title="Trading Journal"
                milestone="Phase 5"
                note="Manual Robinhood journaling comes in Phase 5."
              />
            )}
          </main>
          {nav === 'terminal' && (
            <>
              <RightResizeHandle />
              <DecisionWorkspace />
            </>
          )}
        </div>
        <ErrorBoundary><DashPet /></ErrorBoundary>
      </div>
    </ErrorBoundary>
  )
}
