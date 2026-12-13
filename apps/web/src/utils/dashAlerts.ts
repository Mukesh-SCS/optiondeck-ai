import type { CompanionAlert } from '../components/companion/types'

export function visibleAlerts(rows: CompanionAlert[]) {
  const ended = new Set<string>()
  const now = Date.now()
  // Newest first. A newer exit supersedes earlier watches, even after dismissal.
  return rows.filter((row) => {
    if (row.signal_id && ['exit', 'invalidation'].includes(row.category)) {
      ended.add(row.signal_id)
    }
    if (row.signal_id && ended.has(row.signal_id) && row.category.endsWith('_research')) {
      return false
    }
    // Auto-hide outdated watch cards using structured plan expiration.
    if (
      row.plan_expires_at &&
      row.category.endsWith('_research') &&
      Date.parse(row.plan_expires_at) < now
    ) {
      return false
    }
    return !row.acknowledged
  })
}
