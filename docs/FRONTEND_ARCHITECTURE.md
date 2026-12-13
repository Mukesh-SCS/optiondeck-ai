# Frontend architecture (M2-C)

## Stack

- React 19 + Vite 8 + TypeScript + Tailwind 4
- Zustand store (`store/marketStore.ts`)
- TradingView Lightweight Charts **5.3** (`addSeries`, `createSeriesMarkers`, pane index)
- No additional charting frameworks

## Layout

```
apps/web/src/
  components/
    chart/          TradingChart, ChartToolbar
    decision/       DecisionWorkspace
    layout/         MarketBar, LeftNav, ResizeHandle, UnavailablePage
    signals/        BottomWorkspace
    ai/             (AiSettingsPanel at components root)
  hooks/            useMarketFeed
  store/            marketStore
  services/         (API via lib/api.ts)
  types/            types.ts
  utils/            chartData, workspaceStorage, cn
  pages/            routed via App nav state (no react-router yet)
```

## Data flow

1. Initial REST `GET /api/market/snapshot?timeframe=` for chart candles + indicators.
2. Single WebSocket `/ws/market` — incremental snapshots applied in-place; **no REST refetch on every message**.
3. Research panels poll `/api/decision/current`, `/api/skills/status`, `/api/trade-plans`, `/api/risk/status`, `/api/market/multi-timeframe`, `/api/signals/history` on an interval and after reconnect / lifecycle events.
4. Out-of-order WS payloads skipped when `revision` is older than `lastRevision`.
5. Chart TF mismatch on a research-heavy payload merges research fields only (does not clobber chart candles).

## Separation of concerns

| Concern | Owner |
|---------|--------|
| Indicator math | Rust `optiondesk-indicators` |
| Strategy / signals / plans | Rust `optiondesk-skill-engine` |
| Chart rendering | `TradingChart` |
| Visual prefs | `localStorage` via `workspaceStorage` |
| Server AI settings | `PUT /api/ai/settings` |

Changing overlay colors or chart TF must never alter strategy logic.

## Performance notes

- Chart create once per pane-layout key; ResizeObserver for size only.
- Alerts capped at 200; deduped by event id.
- Production build ~493 KB JS / ~155 KB gzip (measured `npm run build`).
