import {
  CandlestickSeries,
  ColorType,
  createChart,
  createSeriesMarkers,
  HistogramSeries,
  LineSeries,
  LineStyle,
  type IChartApi,
  type IPriceLine,
  type ISeriesApi,
  type ISeriesMarkersPluginApi,
  type SeriesMarker,
  type Time,
  type UTCTimestamp,
} from 'lightweight-charts'
import { useCallback, useEffect, useRef } from 'react'
import { useMarketStore } from '../../store/marketStore'
import type { Candle, Indicators, OverlayToggles } from '../../types'
import {
  isNearRightEdge,
  sanitizeCandles,
  seriesFromBackend,
  toUtc,
} from '../../utils/chartData'
import { ChartToolbar } from './ChartToolbar'

interface ChartHandles {
  chart: IChartApi
  candle: ISeriesApi<'Candlestick'>
  volume: ISeriesApi<'Histogram'>
  ema9: ISeriesApi<'Line'>
  ema21: ISeriesApi<'Line'>
  ema50: ISeriesApi<'Line'>
  sma200: ISeriesApi<'Line'>
  vwap: ISeriesApi<'Line'>
  bbUpper: ISeriesApi<'Line'>
  bbMid: ISeriesApi<'Line'>
  bbLower: ISeriesApi<'Line'>
  rsi: ISeriesApi<'Line'>
  macd: ISeriesApi<'Line'>
  macdSignal: ISeriesApi<'Line'>
  macdHist: ISeriesApi<'Histogram'>
  markers: ISeriesMarkersPluginApi<Time>
  priceLines: IPriceLine[]
}

function clearPriceLines(handles: ChartHandles) {
  for (const pl of handles.priceLines) {
    try {
      handles.candle.removePriceLine(pl)
    } catch {
      /* already removed */
    }
  }
  handles.priceLines = []
}

function addLevel(
  handles: ChartHandles,
  price: number | null | undefined,
  title: string,
  color: string,
  style: LineStyle = LineStyle.Dashed,
) {
  if (price == null || !Number.isFinite(price)) return
  const pl = handles.candle.createPriceLine({
    price,
    color,
    lineWidth: 1,
    lineStyle: style,
    axisLabelVisible: true,
    title,
  })
  handles.priceLines.push(pl)
}

function cssVar(name: string, fallback: string): string {
  const v = getComputedStyle(document.documentElement).getPropertyValue(name).trim()
  return v || fallback
}

function chartTheme() {
  return {
    background: cssVar('--chart-bg', cssVar('--bg-panel', '#0d1420')),
    text: cssVar('--muted', '#8b9bb4'),
    border: cssVar('--border', '#1e2a3a'),
    grid: cssVar('--chart-grid', '#152033'),
    accent: cssVar('--accent', '#3b82f6'),
  }
}

function applyChartTheme(chart: IChartApi) {
  const t = chartTheme()
  chart.applyOptions({
    layout: {
      background: { type: ColorType.Solid, color: t.background },
      textColor: t.text,
      panes: {
        separatorColor: t.border,
        separatorHoverColor: t.accent,
        enableResize: true,
      },
    },
    grid: {
      vertLines: { color: t.grid },
      horzLines: { color: t.grid },
    },
    rightPriceScale: { borderColor: t.border },
    timeScale: { borderColor: t.border },
  })
}

function createHandles(
  host: HTMLElement,
  panes: { volume: boolean; rsi: boolean; macd: boolean },
): ChartHandles {
  const width = Math.max(host.clientWidth, 100)
  const height = Math.max(host.clientHeight, 200)
  const t = chartTheme()

  const chart = createChart(host, {
    width,
    height,
    layout: {
      background: { type: ColorType.Solid, color: t.background },
      textColor: t.text,
      fontSize: 12,
      panes: {
        separatorColor: t.border,
        separatorHoverColor: t.accent,
        enableResize: true,
      },
    },
    grid: {
      vertLines: { color: t.grid },
      horzLines: { color: t.grid },
    },
    crosshair: { mode: 1 },
    rightPriceScale: { borderColor: t.border },
    timeScale: {
      borderColor: t.border,
      timeVisible: true,
      secondsVisible: false,
    },
    localization: {
      locale: 'en-US',
      timeFormatter: (t: number) =>
        new Date(t * 1000).toLocaleString('en-US', {
          timeZone: 'America/New_York',
          month: 'short',
          day: 'numeric',
          hour: '2-digit',
          minute: '2-digit',
        }),
    },
  })

  const candle = chart.addSeries(
    CandlestickSeries,
    {
      upColor: '#22c55e',
      downColor: '#ef4444',
      borderVisible: false,
      wickUpColor: '#22c55e',
      wickDownColor: '#ef4444',
      priceFormat: { type: 'price', precision: 2, minMove: 0.01 },
    },
    0,
  )

  const volPane = panes.volume ? 0 : 0
  const volume = chart.addSeries(
    HistogramSeries,
    {
      priceFormat: { type: 'volume' },
      priceScaleId: 'vol',
    },
    volPane,
  )
  chart.priceScale('vol').applyOptions({
    scaleMargins: { top: 0.78, bottom: 0 },
  })

  const lineBase = {
    priceLineVisible: false,
    lastValueVisible: false,
    crosshairMarkerVisible: false,
  }

  const ema9 = chart.addSeries(LineSeries, { ...lineBase, color: '#60a5fa', lineWidth: 1 }, 0)
  const ema21 = chart.addSeries(LineSeries, { ...lineBase, color: '#f59e0b', lineWidth: 1 }, 0)
  const ema50 = chart.addSeries(LineSeries, { ...lineBase, color: '#a78bfa', lineWidth: 1 }, 0)
  const sma200 = chart.addSeries(LineSeries, { ...lineBase, color: '#94a3b8', lineWidth: 1 }, 0)
  const vwap = chart.addSeries(
    LineSeries,
    { ...lineBase, color: '#f472b6', lineWidth: 1, lineStyle: LineStyle.Dashed },
    0,
  )
  const bbUpper = chart.addSeries(LineSeries, { ...lineBase, color: '#64748b', lineWidth: 1 }, 0)
  const bbMid = chart.addSeries(LineSeries, { ...lineBase, color: '#475569', lineWidth: 1 }, 0)
  const bbLower = chart.addSeries(LineSeries, { ...lineBase, color: '#64748b', lineWidth: 1 }, 0)

  let rsiPane = 1
  let macdPane = panes.rsi ? 2 : 1
  if (!panes.rsi) rsiPane = -1
  if (!panes.macd) macdPane = -1

  const rsi =
    rsiPane >= 0
      ? chart.addSeries(
          LineSeries,
          {
            ...lineBase,
            color: '#eab308',
            lineWidth: 1,
            priceScaleId: 'rsi',
          },
          rsiPane,
        )
      : chart.addSeries(LineSeries, { ...lineBase, color: '#eab308', visible: false }, 0)

  if (rsiPane >= 0) {
    chart.priceScale('rsi', rsiPane).applyOptions({ scaleMargins: { top: 0.1, bottom: 0.1 } })
  }

  const macd =
    macdPane >= 0
      ? chart.addSeries(LineSeries, { ...lineBase, color: '#38bdf8', lineWidth: 1 }, macdPane)
      : chart.addSeries(LineSeries, { ...lineBase, color: '#38bdf8', visible: false }, 0)
  const macdSignal =
    macdPane >= 0
      ? chart.addSeries(LineSeries, { ...lineBase, color: '#f97316', lineWidth: 1 }, macdPane)
      : chart.addSeries(LineSeries, { ...lineBase, color: '#f97316', visible: false }, 0)
  const macdHist =
    macdPane >= 0
      ? chart.addSeries(HistogramSeries, { priceFormat: { type: 'price', precision: 3 } }, macdPane)
      : chart.addSeries(HistogramSeries, { visible: false }, 0)

  const markers = createSeriesMarkers(candle, [])

  return {
    chart,
    candle,
    volume,
    ema9,
    ema21,
    ema50,
    sma200,
    vwap,
    bbUpper,
    bbMid,
    bbLower,
    rsi,
    macd,
    macdSignal,
    macdHist,
    markers,
    priceLines: [],
  }
}

function signalMarkers(
  signals: unknown,
  selectedId: string | null,
): SeriesMarker<UTCTimestamp>[] {
  if (!Array.isArray(signals)) return []
  const out: SeriesMarker<UTCTimestamp>[] = []
  for (const raw of signals) {
    if (!raw || typeof raw !== 'object') continue
    const s = raw as Record<string, unknown>
    const t = Number(s.trigger_candle_time ?? s.trigger_time ?? s.time)
    if (!Number.isFinite(t)) continue
    const dir = String(s.direction ?? '').toUpperCase()
    const life = String(s.lifecycle ?? s.setup_state ?? s.state ?? '').toUpperCase()
    const bullish = dir.includes('BULL') || dir === 'CALL'
    const confirmed = life.includes('CONFIRM') || life === 'TRIGGERED' || life === 'ACTIVE'
    const invalid = life.includes('INVALID')
    const expired = life.includes('EXPIR')
    let shape: SeriesMarker<UTCTimestamp>['shape'] = bullish ? 'arrowUp' : 'arrowDown'
    let color = bullish ? '#22c55e' : '#ef4444'
    if (!confirmed) {
      color = bullish ? '#86efac' : '#fca5a5'
      shape = 'circle'
    }
    if (invalid) {
      color = '#f59e0b'
      shape = 'square'
    }
    if (expired) {
      color = '#64748b'
      shape = 'square'
    }
    const id = String(s.signal_id ?? s.id ?? '')
    out.push({
      time: toUtc(t),
      position: bullish ? 'belowBar' : 'aboveBar',
      color: selectedId && id === selectedId ? '#3b82f6' : color,
      shape,
      text: id ? id.slice(0, 8) : life.slice(0, 6),
      id,
    })
  }
  return out
}

function applyData(
  handles: ChartHandles,
  candles: Candle[],
  overlays: OverlayToggles,
  indicators: Indicators | null | undefined,
  signals: unknown,
  selectedSignalId: string | null,
  plans: Record<string, unknown> | null,
  followMarket: boolean,
  fitOnce: boolean,
) {
  const range = handles.chart.timeScale().getVisibleLogicalRange()
  const logical = range ? { from: range.from, to: range.to } : null

  handles.candle.setData(
    candles.map((c) => ({
      time: toUtc(c.time),
      open: c.open,
      high: c.high,
      low: c.low,
      close: c.close,
    })),
  )

  handles.volume.setData(
    overlays.volume
      ? candles.map((c) => ({
          time: toUtc(c.time),
          value: c.volume ?? 0,
          color: c.close >= c.open ? 'rgba(34,197,94,0.35)' : 'rgba(239,68,68,0.35)',
        }))
      : [],
  )

  const times = indicators?.times ?? candles.map((c) => c.time)
  handles.ema9.setData(overlays.ema9 ? seriesFromBackend(times, indicators?.ema9_series) : [])
  handles.ema21.setData(overlays.ema21 ? seriesFromBackend(times, indicators?.ema21_series) : [])
  handles.ema50.setData(overlays.ema50 ? seriesFromBackend(times, indicators?.ema50_series) : [])
  handles.sma200.setData(
    overlays.sma200 ? seriesFromBackend(times, indicators?.sma200_series) : [],
  )
  handles.vwap.setData(overlays.vwap ? seriesFromBackend(times, indicators?.vwap_series) : [])
  handles.bbUpper.setData(
    overlays.bollinger ? seriesFromBackend(times, indicators?.bb_upper_series) : [],
  )
  handles.bbMid.setData(
    overlays.bollinger ? seriesFromBackend(times, indicators?.bb_mid_series) : [],
  )
  handles.bbLower.setData(
    overlays.bollinger ? seriesFromBackend(times, indicators?.bb_lower_series) : [],
  )
  handles.rsi.setData(seriesFromBackend(times, indicators?.rsi14_series))
  handles.macd.setData(seriesFromBackend(times, indicators?.macd_series))
  handles.macdSignal.setData(seriesFromBackend(times, indicators?.macd_signal_series))
  handles.macdHist.setData(
    (indicators?.macd_hist_series ?? []).flatMap((v, i) => {
      if (v == null || !Number.isFinite(v) || !times[i]) return []
      return [
        {
          time: toUtc(times[i]),
          value: v,
          color: v >= 0 ? 'rgba(34,197,94,0.5)' : 'rgba(239,68,68,0.5)',
        },
      ]
    }),
  )

  handles.markers.setMarkers(
    overlays.signals ? signalMarkers(signals, selectedSignalId) : [],
  )

  clearPriceLines(handles)
  if (overlays.sessionLevels) {
    addLevel(handles, indicators?.session_open, 'Open', '#94a3b8', LineStyle.Dotted)
    addLevel(handles, indicators?.session_high, 'SH', '#22c55e', LineStyle.SparseDotted)
    addLevel(handles, indicators?.session_low, 'SL', '#ef4444', LineStyle.SparseDotted)
    addLevel(handles, indicators?.previous_session_high, 'PDH', '#86efac')
    addLevel(handles, indicators?.previous_session_low, 'PDL', '#fca5a5')
  }
  if (overlays.openingRange) {
    addLevel(handles, indicators?.or_high, 'ORH', '#38bdf8')
    addLevel(handles, indicators?.or_low, 'ORL', '#38bdf8')
  }
  if (overlays.planLevels && plans) {
    const list = (plans.plans as Record<string, unknown>[] | undefined) ?? []
    const plan = list[0]
    if (plan) {
      addLevel(handles, Number(plan.reference_entry_price), 'Entry*', '#3b82f6', LineStyle.Solid)
      addLevel(
        handles,
        Number(plan.structural_invalidation),
        'Inv*',
        '#f59e0b',
        LineStyle.Solid,
      )
      const targets = plan.hypothetical_targets
      if (Array.isArray(targets)) {
        targets.forEach((t, i) =>
          addLevel(handles, Number(t), `T${i + 1}*`, '#22c55e', LineStyle.Dashed),
        )
      }
    }
  }

  // Manual drawings as price lines
  const drawings = useMarketStore.getState().drawings
  for (const d of drawings) {
    if (d.kind === 'hline' && d.points[0]?.price != null) {
      addLevel(handles, d.points[0].price, d.label ?? 'H', d.color, LineStyle.Solid)
    }
  }

  if (fitOnce && candles.length > 0) {
    handles.chart.timeScale().fitContent()
    return
  }

  const last = candles[candles.length - 1]?.time
  const shouldFollow =
    followMarket &&
    (!logical ||
      isNearRightEdge(
        Number(logical.from),
        Number(logical.to),
        candles.length - 1,
        4,
        1,
      ))

  if (shouldFollow && last != null) {
    handles.chart.timeScale().scrollToRealTime()
  } else if (logical) {
    handles.chart.timeScale().setVisibleLogicalRange(logical)
  }
}

export function TradingChart() {
  const hostRef = useRef<HTMLDivElement>(null)
  const wrapRef = useRef<HTMLDivElement>(null)
  const handlesRef = useRef<ChartHandles | null>(null)
  const aliveRef = useRef(0)
  const fittedRef = useRef(false)
  const lastTfRef = useRef<string | null>(null)

  const snapshot = useMarketStore((s) => s.snapshot)
  const overlays = useMarketStore((s) => s.overlays)
  const followMarket = useMarketStore((s) => s.followMarket)
  const showRsiPane = useMarketStore((s) => s.showRsiPane)
  const showMacdPane = useMarketStore((s) => s.showMacdPane)
  const showVolumePane = useMarketStore((s) => s.showVolumePane)
  const selectedSignalId = useMarketStore((s) => s.selectedSignalId)
  const plans = useMarketStore((s) => s.plans)
  const timeframe = useMarketStore((s) => s.timeframe)
  const drawings = useMarketStore((s) => s.drawings)
  const drawingTool = useMarketStore((s) => s.drawingTool)
  const addDrawing = useMarketStore((s) => s.addDrawing)
  const setSelectedSignalId = useMarketStore((s) => s.setSelectedSignalId)
  const setOhlcvHover = useMarketStore((s) => s.setOhlcvHover)
  const theme = useMarketStore((s) => s.theme)

  const remountKey = `${showRsiPane}-${showMacdPane}-${showVolumePane}`

  useEffect(() => {
    const h = handlesRef.current
    if (h) applyChartTheme(h.chart)
  }, [theme])

  useEffect(() => {
    const host = hostRef.current
    if (!host) return
    let disposed = false
    let ro: ResizeObserver | null = null
    const gen = ++aliveRef.current
    fittedRef.current = false

    const mount = () => {
      if (disposed || aliveRef.current !== gen) return
      if (handlesRef.current) return
      if (host.clientWidth < 40 || host.clientHeight < 40) return
      try {
        handlesRef.current = createHandles(host, {
          volume: showVolumePane,
          rsi: showRsiPane,
          macd: showMacdPane,
        })
        const h = handlesRef.current
        h.chart.subscribeCrosshairMove((param) => {
          if (!param.time || !param.seriesData) {
            setOhlcvHover(null)
            return
          }
          const c = param.seriesData.get(h.candle) as
            | { open: number; high: number; low: number; close: number }
            | undefined
          const v = param.seriesData.get(h.volume) as { value: number } | undefined
          if (c) {
            setOhlcvHover({
              time: Number(param.time),
              open: c.open,
              high: c.high,
              low: c.low,
              close: c.close,
              volume: v?.value,
            })
          }
        })
        h.chart.subscribeClick((param) => {
          const tool = useMarketStore.getState().drawingTool
          if (tool === 'hline' && param.point) {
            const price = h.candle.coordinateToPrice(param.point.y)
            if (price != null) {
              addDrawing({
                id: `d-${Date.now()}`,
                kind: 'hline',
                symbol: 'SPY',
                points: [{ price: Number(price) }],
                color: '#e2e8f0',
                label: 'Manual',
                createdAt: new Date().toISOString(),
              })
            }
          }
          // Marker selection via nearest signal time
          if (param.time) {
            const t = Number(param.time)
            const hits = useMarketStore.getState().snapshot?.signals
            if (Array.isArray(hits)) {
              const match = hits.find((raw) => {
                const s = raw as unknown as Record<string, unknown>
                return Math.abs(Number(s.trigger_candle_time) - t) < 2
              }) as unknown as Record<string, unknown> | undefined
              if (match?.signal_id) setSelectedSignalId(String(match.signal_id))
            }
          }
        })
        const snap = useMarketStore.getState().snapshot
        applyData(
          h,
          sanitizeCandles(snap?.candles),
          useMarketStore.getState().overlays,
          snap?.indicators,
          snap?.signals ?? snap?.strategies,
          useMarketStore.getState().selectedSignalId,
          useMarketStore.getState().plans,
          useMarketStore.getState().followMarket,
          true,
        )
        fittedRef.current = true
      } catch (err) {
        console.error('chart create failed', err)
        handlesRef.current = null
      }
    }

    const raf = requestAnimationFrame(() => {
      mount()
      ro = new ResizeObserver(() => {
        if (!handlesRef.current) {
          mount()
          return
        }
        handlesRef.current.chart.applyOptions({
          width: Math.max(host.clientWidth, 100),
          height: Math.max(host.clientHeight, 200),
        })
      })
      ro.observe(host)
    })

    return () => {
      disposed = true
      cancelAnimationFrame(raf)
      ro?.disconnect()
      const h = handlesRef.current
      handlesRef.current = null
      try {
        h?.chart.remove()
      } catch {
        /* ignore */
      }
    }
    // remount when pane layout changes
  }, [remountKey, addDrawing, setOhlcvHover, setSelectedSignalId, showMacdPane, showRsiPane, showVolumePane])

  useEffect(() => {
    const handles = handlesRef.current
    if (!handles) return
    const tfChanged = lastTfRef.current !== timeframe
    lastTfRef.current = timeframe
    try {
      applyData(
        handles,
        sanitizeCandles(snapshot?.candles),
        overlays,
        snapshot?.indicators,
        snapshot?.signals ?? snapshot?.strategies,
        selectedSignalId,
        plans,
        followMarket,
        tfChanged,
      )
      if (tfChanged) fittedRef.current = true
    } catch (err) {
      console.error('chart update failed', err)
    }
  }, [
    snapshot,
    overlays,
    followMarket,
    selectedSignalId,
    plans,
    timeframe,
    drawings,
    drawingTool,
  ])

  const onFit = useCallback(() => {
    handlesRef.current?.chart.timeScale().fitContent()
  }, [])
  const onReset = useCallback(() => {
    handlesRef.current?.chart.timeScale().resetTimeScale()
    handlesRef.current?.chart.priceScale('right').applyOptions({})
    handlesRef.current?.chart.timeScale().fitContent()
  }, [])
  const onScrollLatest = useCallback(() => {
    handlesRef.current?.chart.timeScale().scrollToRealTime()
    useMarketStore.getState().setFollowMarket(true)
  }, [])
  const onScreenshot = useCallback(() => {
    const canvas = hostRef.current?.querySelector('canvas')
    if (!canvas) return
    const url = canvas.toDataURL('image/png')
    const a = document.createElement('a')
    a.href = url
    a.download = `optiondesk-${Date.now()}.png`
    a.click()
  }, [])
  const onFullscreen = useCallback(() => {
    const el = wrapRef.current
    if (!el) return
    if (document.fullscreenElement) void document.exitFullscreen()
    else void el.requestFullscreen()
  }, [])

  const empty = sanitizeCandles(snapshot?.candles).length === 0

  return (
    <div ref={wrapRef} className="flex h-full min-h-0 flex-col bg-[var(--bg-panel)]">
      <ChartToolbar
        onFit={onFit}
        onReset={onReset}
        onScreenshot={onScreenshot}
        onFullscreen={onFullscreen}
        onScrollLatest={onScrollLatest}
      />
      <div className="relative min-h-0 flex-1">
        <div ref={hostRef} className="absolute inset-0" />
        {empty && (
          <div className="pointer-events-none absolute inset-0 flex items-center justify-center bg-[var(--bg-panel)]/85">
            <div className="text-center text-xs text-[var(--muted)]">
              Waiting for SPY candles…
            </div>
          </div>
        )}
      </div>
    </div>
  )
}

/** @deprecated use TradingChart */
export { TradingChart as PriceChart }
