import assert from 'node:assert/strict'
import { test } from 'node:test'
import type { CompanionAlert } from '../components/companion/types'
import { visibleAlerts } from './dashAlerts'

test('dismissed invalidation still retires the matching watch', () => {
  const rows = [
    { category: 'invalidation', signal_id: 'a', acknowledged: true },
    { category: 'put_research', signal_id: 'a' },
    { category: 'call_research', signal_id: 'b' },
    { category: 'news', signal_id: null },
  ] as CompanionAlert[]
  assert.deepEqual(visibleAlerts(rows), rows.slice(2))
})

test('expired plan timestamp hides outdated watch cards', () => {
  const past = new Date(Date.now() - 60_000).toISOString()
  const future = new Date(Date.now() + 3600_000).toISOString()
  const rows = [
    {
      category: 'call_research',
      signal_id: 'old',
      acknowledged: false,
      plan_expires_at: past,
    },
    {
      category: 'put_research',
      signal_id: 'live',
      acknowledged: false,
      plan_expires_at: future,
    },
  ] as CompanionAlert[]
  const visible = visibleAlerts(rows)
  assert.equal(visible.length, 1)
  assert.equal(visible[0].signal_id, 'live')
})
