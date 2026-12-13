import assert from 'node:assert/strict'
import { describe, it } from 'node:test'
import { isNearRightEdge, sanitizeCandles, seriesFromBackend } from './chartData'

describe('sanitizeCandles', () => {
  it('dedupes by time and sorts', () => {
    const out = sanitizeCandles([
      { time: 20, open: 1, high: 2, low: 0.5, close: 1.5, volume: 10 },
      { time: 10, open: 1, high: 2, low: 0.5, close: 1.2, volume: 5 },
      { time: 20, open: 1.1, high: 2.1, low: 0.6, close: 1.6, volume: 11 },
    ])
    assert.equal(out.length, 2)
    assert.equal(out[0].time, 10)
    assert.equal(out[1].close, 1.6)
  })

  it('drops invalid rows', () => {
    const out = sanitizeCandles([
      { time: NaN, open: 1, high: 2, low: 0.5, close: 1 },
      null as unknown as never,
    ])
    assert.equal(out.length, 0)
  })
})

describe('seriesFromBackend', () => {
  it('skips nulls without fabricating', () => {
    const pts = seriesFromBackend([1, 2, 3], [10, null, 12])
    assert.deepEqual(
      pts.map((p) => [Number(p.time), p.value]),
      [
        [1, 10],
        [3, 12],
      ],
    )
  })
})

describe('isNearRightEdge', () => {
  it('detects follow-market proximity', () => {
    assert.equal(isNearRightEdge(0, 10, 12, 3, 1), true)
    assert.equal(isNearRightEdge(0, 5, 20, 3, 1), false)
  })
})
