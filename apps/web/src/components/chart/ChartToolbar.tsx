import {
  Camera,
  Crosshair,
  Maximize2,
  MoveHorizontal,
  Redo2,
  Square,
  Trash2,
} from 'lucide-react'
import { useMarketStore } from '../../store/marketStore'
import type { DrawingTool, Timeframe } from '../../types'
import { cn } from '../../utils/cn'

const TFS: Timeframe[] = ['1m', '5m', '15m', '30m', '1h', '1d']

const TOOLS: Array<{ id: DrawingTool; label: string; icon: typeof Crosshair }> = [
  { id: 'none', label: 'Cursor', icon: Crosshair },
  { id: 'hline', label: 'Horizontal', icon: MoveHorizontal },
  { id: 'vline', label: 'Vertical', icon: Redo2 },
  { id: 'trend', label: 'Trend', icon: Redo2 },
  { id: 'rect', label: 'Rectangle', icon: Square },
  { id: 'note', label: 'Note', icon: Square },
]

export function ChartToolbar({
  onFit,
  onReset,
  onScreenshot,
  onFullscreen,
  onScrollLatest,
}: {
  onFit: () => void
  onReset: () => void
  onScreenshot: () => void
  onFullscreen: () => void
  onScrollLatest: () => void
}) {
  const timeframe = useMarketStore((s) => s.timeframe)
  const setTimeframe = useMarketStore((s) => s.setTimeframe)
  const strategyTimeframe = useMarketStore((s) => s.strategyTimeframe)
  const overlays = useMarketStore((s) => s.overlays)
  const toggleOverlay = useMarketStore((s) => s.toggleOverlay)
  const followMarket = useMarketStore((s) => s.followMarket)
  const setFollowMarket = useMarketStore((s) => s.setFollowMarket)
  const drawingTool = useMarketStore((s) => s.drawingTool)
  const setDrawingTool = useMarketStore((s) => s.setDrawingTool)
  const drawings = useMarketStore((s) => s.drawings)
  const setDrawings = useMarketStore((s) => s.setDrawings)
  const showRsi = useMarketStore((s) => s.showRsiPane)
  const showMacd = useMarketStore((s) => s.showMacdPane)
  const setShowRsi = useMarketStore((s) => s.setShowRsiPane)
  const setShowMacd = useMarketStore((s) => s.setShowMacdPane)
  const ohlcv = useMarketStore((s) => s.ohlcvHover)

  return (
    <div className="flex flex-wrap items-center gap-2 border-b border-[var(--border)] bg-[var(--bg-panel)] px-2 py-1 text-[13px]">
      <div className="flex items-center gap-0.5">
        {TFS.map((tf) => (
          <button
            key={tf}
            type="button"
            onClick={() => setTimeframe(tf)}
            className={cn(
              'rounded px-2 py-0.5',
              timeframe === tf
                ? 'bg-[var(--accent)] text-white'
                : 'text-[var(--muted)] hover:bg-[var(--bg-elevated)]',
            )}
          >
            {tf}
          </button>
        ))}
      </div>
      <span className="text-[var(--muted)]" title="Canonical strategy feed (independent of chart)">
        Strat {strategyTimeframe}
      </span>
      <div className="h-4 w-px bg-[var(--border)]" />
      {(
        [
          ['ema9', 'EMA9'],
          ['ema21', 'EMA21'],
          ['ema50', 'EMA50'],
          ['sma200', 'SMA200'],
          ['vwap', 'VWAP'],
          ['bollinger', 'BB'],
          ['sessionLevels', 'Sess'],
          ['openingRange', 'OR'],
          ['planLevels', 'Plan'],
          ['signals', 'Sig'],
        ] as const
      ).map(([k, label]) => (
        <button
          key={k}
          type="button"
          onClick={() => toggleOverlay(k)}
          className={cn(
            'rounded border px-1.5 py-0.5',
            overlays[k]
              ? 'border-[var(--accent)] text-[var(--text)]'
              : 'border-[var(--border)] text-[var(--muted)]',
          )}
        >
          {label}
        </button>
      ))}
      <button
        type="button"
        onClick={() => setShowRsi(!showRsi)}
        className={cn(
          'rounded border px-1.5 py-0.5',
          showRsi ? 'border-[var(--accent)]' : 'border-[var(--border)] text-[var(--muted)]',
        )}
      >
        RSI
      </button>
      <button
        type="button"
        onClick={() => setShowMacd(!showMacd)}
        className={cn(
          'rounded border px-1.5 py-0.5',
          showMacd ? 'border-[var(--accent)]' : 'border-[var(--border)] text-[var(--muted)]',
        )}
      >
        MACD
      </button>
      <div className="h-4 w-px bg-[var(--border)]" />
      {TOOLS.map(({ id, label, icon: Icon }) => (
        <button
          key={id}
          type="button"
          title={label}
          onClick={() => setDrawingTool(id)}
          className={cn(
            'rounded p-1',
            drawingTool === id ? 'bg-[var(--bg-elevated)] text-[var(--text)]' : 'text-[var(--muted)]',
          )}
        >
          <Icon className="h-3.5 w-3.5" />
        </button>
      ))}
      <button
        type="button"
        title="Clear drawings"
        className="rounded p-1 text-[var(--muted)] hover:text-[var(--red)]"
        onClick={() => setDrawings([])}
        disabled={drawings.length === 0}
      >
        <Trash2 className="h-3.5 w-3.5" />
      </button>
      <div className="h-4 w-px bg-[var(--border)]" />
      <button
        type="button"
        onClick={() => setFollowMarket(!followMarket)}
        className={cn(
          'rounded border px-1.5 py-0.5',
          followMarket ? 'border-[var(--green)] text-[var(--green)]' : 'border-[var(--border)] text-[var(--muted)]',
        )}
      >
        Follow
      </button>
      <button type="button" className="text-[var(--muted)] hover:text-[var(--text)]" onClick={onScrollLatest}>
        Latest
      </button>
      <button type="button" className="text-[var(--muted)] hover:text-[var(--text)]" onClick={onFit}>
        Fit
      </button>
      <button type="button" className="text-[var(--muted)] hover:text-[var(--text)]" onClick={onReset}>
        Reset
      </button>
      <button type="button" className="rounded p-1 text-[var(--muted)]" onClick={onScreenshot} title="Screenshot">
        <Camera className="h-3.5 w-3.5" />
      </button>
      <button type="button" className="rounded p-1 text-[var(--muted)]" onClick={onFullscreen} title="Fullscreen">
        <Maximize2 className="h-3.5 w-3.5" />
      </button>
      {ohlcv && (
        <div className="ml-auto flex gap-2 font-mono tabular-nums text-[var(--muted)]">
          <span>O {ohlcv.open?.toFixed(2)}</span>
          <span>H {ohlcv.high?.toFixed(2)}</span>
          <span>L {ohlcv.low?.toFixed(2)}</span>
          <span>C {ohlcv.close?.toFixed(2)}</span>
          <span>V {ohlcv.volume != null ? Math.round(ohlcv.volume).toLocaleString() : '—'}</span>
        </div>
      )}
    </div>
  )
}
