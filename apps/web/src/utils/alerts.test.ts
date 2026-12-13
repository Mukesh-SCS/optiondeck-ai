import assert from 'node:assert/strict'
import { describe, it } from 'node:test'

/** Pure dedupe helper mirrored by marketStore.pushAlert */
function dedupeAlerts(
  existing: Array<{ id: string }>,
  next: { id: string },
): Array<{ id: string }> {
  if (existing.some((x) => x.id === next.id)) return existing
  return [next, ...existing].slice(0, 200)
}

describe('alert deduplication', () => {
  it('ignores duplicate event ids', () => {
    const a = [{ id: 'sig-1-CONFIRMED' }]
    const b = dedupeAlerts(a, { id: 'sig-1-CONFIRMED' })
    assert.equal(b.length, 1)
  })

  it('accepts new ids', () => {
    const a = [{ id: 'a' }]
    const b = dedupeAlerts(a, { id: 'b' })
    assert.equal(b.length, 2)
    assert.equal(b[0].id, 'b')
  })
})
