import {
  CandlestickSeries,
  ColorType,
  createChart,
  HistogramSeries,
  LineSeries,
  LineStyle,
  type IChartApi,
  type ISeriesApi,
  type UTCTimestamp,
} from 'lightweight-charts'
import { useEffect, useRef } from 'react'
import { useMarketStore } from '../store/marketStore'
import type { Candle } from '../types'

type LinePoint = { time: UTCTimestamp; value: number }

function toUtc(t: number): UTCTimestamp {
  return Math.floor(t) as UTCTimestamp
}

function sanitizeCandles(raw: Candle[] | null | undefined): Candle[] {
  if (!Array.isArray(raw)) return []
  const byTime = new Map<number, Candle>()
  for (const c of raw) {
    if (!c || typeof c !== 'object') continue
    const time = Math.floor(Number(c.time))
    const open = Number(c.open)
    const high = Number(c.high)
    const low = Number(c.low)
    const close = Number(c.close)
    if (![time, open, high, low, close].every(Number.isFinite)) continue
    byTime.set(time, {
      time,
      open,
      high: Math.max(high, open, close),
      low: Math.min(low, open, close),
      close,
      volume: Number.isFinite(Number(c.volume)) ? Number(c.volume) : 0,
      incomplete: Boolean(c.incomplete),
    })
  }
  return [...byTime.entries()]
    .sort((a, b) => a[0] - b[0])
    .map(([, c]) => c)
}

function emaPoints(candles: Candle[], period: number): LinePoint[] {
  if (candles.length < period) return []
  const alpha = 2 / (period + 1)
  let e = candles.slice(0, period).reduce((s, c) => s + c.close, 0) / period
  const out: LinePoint[] = [{ time: toUtc(candles[period - 1].time), value: e }]
  for (let i = period; i < candles.length; i++) {
    e = alpha * candles[i].close + (1 - alpha) * e
    out.push({ time: toUtc(candles[i].time), value: e })
  }
  return out
}

function vwapPoints(candles: Candle[]): LinePoint[] {
  let pv = 0
  let vol = 0
  const out: LinePoint[] = []
  for (const c of candles) {
    const v = c.volume ?? 0
    if (!(v > 0)) continue
    pv += ((c.high + c.low + c.close) / 3) * v
    vol += v
    out.push({ time: toUtc(c.time), value: pv / vol })
  }
  return out
}

interface ChartHandles {
  chart: IChartApi
  candle: ISeriesApi<'Candlestick'>
  volume: ISeriesApi<'Histogram'>
  ema9: ISeriesApi<'Line'>
  ema21: ISeriesApi<'Line'>
  ema50: ISeriesApi<'Line'>
  vwap: ISeriesApi<'Line'>
}

function createHandles(host: HTMLElement): ChartHandles {
  const width = Math.max(host.clientWidth, 100)
  const height = Math.max(host.clientHeight, 200)

  const chart = createChart(host, {
    width,
    height,
    layout: {
      background: { type: ColorType.Solid, color: '#0d1420' },
      textColor: '#8b9bb4',
      fontSize: 11,
    },
    grid: {
      vertLines: { color: '#152033' },
      horzLines: { color: '#152033' },
    },
    crosshair: { mode: 1 },
    rightPriceScale: { borderColor: '#1e2a3a' },
    timeScale: {
      borderColor: '#1e2a3a',
      timeVisible: true,
      secondsVisible: false,
    },
  })

  const candle = chart.addSeries(CandlestickSeries, {
    upColor: '#22c55e',
    downColor: '#ef4444',
    borderVisible: false,
    wickUpColor: '#22c55e',
    wickDownColor: '#ef4444',
  })

  const volume = chart.addSeries(HistogramSeries, {
    priceFormat: { type: 'volume' },
    priceScaleId: 'vol',
  })
  chart.priceScale('vol').applyOptions({
    scaleMargins: { top: 0.78, bottom: 0 },
  })

  const lineBase = {
    priceLineVisible: false,
    lastValueVisible: false,
    crosshairMarkerVisible: false,
  }

  const ema9 = chart.addSeries(LineSeries, {
    ...lineBase,
    color: '#60a5fa',
    lineWidth: 1,
  })
  const ema21 = chart.addSeries(LineSeries, {
    ...lineBase,
    color: '#f59e0b',
    lineWidth: 1,
  })
  const ema50 = chart.addSeries(LineSeries, {
    ...lineBase,
    color: '#a78bfa',
    lineWidth: 1,
  })
  const vwap = chart.addSeries(LineSeries, {
    ...lineBase,
    color: '#f472b6',
    lineWidth: 1,
    lineStyle: LineStyle.Dashed,
  })

  return { chart, candle, volume, ema9, ema21, ema50, vwap }
}

function applyData(handles: ChartHandles, candles: Candle[], overlays: {
  ema9: boolean
  ema21: boolean
  ema50: boolean
  vwap: boolean
  volume: boolean
}) {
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
          color:
            c.close >= c.open
              ? 'rgba(34,197,94,0.35)'
              : 'rgba(239,68,68,0.35)',
        }))
      : [],
  )

  handles.ema9.setData(overlays.ema9 ? emaPoints(candles, 9) : [])
  handles.ema21.setData(overlays.ema21 ? emaPoints(candles, 21) : [])
  handles.ema50.setData(overlays.ema50 ? emaPoints(candles, 50) : [])
  handles.vwap.setData(overlays.vwap ? vwapPoints(candles) : [])

  if (candles.length > 0) {
    handles.chart.timeScale().fitContent()
  }
}

export function PriceChart() {
  const hostRef = useRef<HTMLDivElement>(null)
  const handlesRef = useRef<ChartHandles | null>(null)
  const aliveRef = useRef(0)

  const snapshot = useMarketStore((s) => s.snapshot)
  const overlays = useMarketStore((s) => s.overlays)

  // Create chart only after the host has a real layout size.
  useEffect(() => {
    const host = hostRef.current
    if (!host) return

    let disposed = false
    let ro: ResizeObserver | null = null
    const gen = ++aliveRef.current

    const mount = () => {
      if (disposed || aliveRef.current !== gen) return
      if (handlesRef.current) return
      if (host.clientWidth < 40 || host.clientHeight < 40) return

      try {
        handlesRef.current = createHandles(host)
        const candles = sanitizeCandles(useMarketStore.getState().snapshot?.candles)
        const ov = useMarketStore.getState().overlays
        applyData(handlesRef.current, candles, ov)
      } catch (err) {
        console.error('chart create failed', err)
        handlesRef.current = null
      }
    }

    // Wait a frame so flex layout has computed height.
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
  }, [])

  // Push data updates into an already-created chart.
  useEffect(() => {
    const handles = handlesRef.current
    if (!handles) return
    try {
      applyData(handles, sanitizeCandles(snapshot?.candles), overlays)
    } catch (err) {
      console.error('chart update failed', err)
    }
  }, [snapshot, overlays])

  const empty = sanitizeCandles(snapshot?.candles).length === 0

  return (
    <div className="relative h-full min-h-[420px] w-full">
      <div ref={hostRef} className="absolute inset-0" />
      {empty && (
        <div className="pointer-events-none absolute inset-0 flex items-center justify-center bg-[#0d1420]/85">
          <div className="text-center text-xs text-[var(--muted)]">
            Waiting for SPY candles…
          </div>
        </div>
      )}
    </div>
  )
}
