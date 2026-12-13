import type { UTCTimestamp } from 'lightweight-charts'
import type { Candle } from '../types'

export type LinePoint = { time: UTCTimestamp; value: number }

export function toUtc(t: number): UTCTimestamp {
  return Math.floor(t) as UTCTimestamp
}

export function sanitizeCandles(raw: Candle[] | null | undefined): Candle[] {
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

/** Prefer backend series — never invent missing points. */
export function seriesFromBackend(
  times: number[] | undefined,
  values: Array<number | null> | undefined,
): LinePoint[] {
  if (!times?.length || !values?.length) return []
  const n = Math.min(times.length, values.length)
  const out: LinePoint[] = []
  for (let i = 0; i < n; i++) {
    const v = values[i]
    if (v == null || !Number.isFinite(v)) continue
    out.push({ time: toUtc(times[i]), value: v })
  }
  return out
}

export function isNearRightEdge(
  from: number | undefined,
  to: number | undefined,
  lastTime: number | undefined,
  thresholdBars = 3,
  barSeconds = 300,
): boolean {
  if (from == null || to == null || lastTime == null) return true
  return lastTime - to <= thresholdBars * barSeconds
}
