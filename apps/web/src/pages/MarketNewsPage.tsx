import { apiFetch } from '../lib/api'
import { useCallback, useEffect, useState } from 'react'

interface NewsItem {
  news_id: string
  provider: string
  publisher: string
  headline: string
  source_url: string
  summary?: string | null
  published_at?: string | null
  first_observed_at: string
  event_category: string
  spy_relevance_score: number
  tags: string[]
  reliability: string
}

interface EconEvent {
  event_id: string
  name: string
  official_url: string
  scheduled_at: string
  category: string
  release_status: string
  consensus_value?: string | null
  relevance: string
}

function fmtNy(iso?: string | null) {
  if (!iso) return '—'
  try {
    return new Date(iso).toLocaleString('en-US', { timeZone: 'America/New_York' })
  } catch {
    return iso
  }
}

export function MarketNewsPage() {
  const [items, setItems] = useState<NewsItem[]>([])
  const [events, setEvents] = useState<EconEvent[]>([])
  const [error, setError] = useState<string | null>(null)
  const [loading, setLoading] = useState(true)
  const [q, setQ] = useState('')
  const [cat, setCat] = useState('ALL')
  const [selected, setSelected] = useState<NewsItem | null>(null)
  const [refreshing, setRefreshing] = useState(false)
  const [proximity, setProximity] = useState<{ name: string; hours: number } | null>(null)

  const load = useCallback(async () => {
    setLoading(true)
    try {
      const [n, e] = await Promise.all([
        apiFetch('/api/news?min_score=0.1&limit=80').then((r) => r.json()),
        apiFetch('/api/economic-calendar/upcoming').then((r) => r.json()),
      ])
      setItems((n.items as NewsItem[]) ?? [])
      setEvents((e.events as EconEvent[]) ?? [])
      setProximity(e.proximity ?? null)
      setError(n.error ?? e.error ?? null)
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed to load news')
    } finally {
      setLoading(false)
    }
  }, [])

  useEffect(() => {
    const timer = window.setTimeout(load, 0)
    return () => window.clearTimeout(timer)
  }, [load])

  const refresh = async () => {
    setRefreshing(true)
    try {
      const res = await apiFetch('/api/news/refresh', { method: 'POST', signal: AbortSignal.timeout(60000) })
      if (!res.ok) throw new Error('News refresh failed')
      await load()
    } catch {
      setError('Could not refresh news. Showing previously loaded headlines.')
    } finally {
      setRefreshing(false)
    }
  }

  const filtered = items.filter((it) => {
    if (q && !`${it.headline} ${it.summary ?? ''}`.toLowerCase().includes(q.toLowerCase())) {
      return false
    }
    if (cat !== 'ALL' && !String(it.event_category).toUpperCase().includes(cat)) return false
    return true
  })

  return (
    <div className="flex h-full min-h-0 flex-col gap-3 overflow-hidden p-3">
      <div className="flex flex-wrap items-center gap-2">
        <h1 className="text-base font-semibold">Market News</h1>
        <button
          type="button"
          onClick={() => void refresh()}
          disabled={refreshing}
          className="rounded bg-[var(--accent)] px-2 py-1 text-[13px] text-white disabled:opacity-50"
        >
          {refreshing ? 'Refreshing…' : 'Refresh feeds'}
        </button>
        <input
          value={q}
          onChange={(e) => setQ(e.target.value)}
          placeholder="Search headlines…"
          className="rounded border border-[var(--border)] bg-[var(--bg)] px-2 py-1 text-[13px]"
        />
        <select
          value={cat}
          onChange={(e) => setCat(e.target.value)}
          className="rounded border border-[var(--border)] bg-[var(--bg)] px-2 py-1 text-[13px]"
        >
          <option value="ALL">All categories</option>
          <option value="MONETARY">Monetary</option>
          <option value="INFLATION">Inflation</option>
          <option value="EMPLOYMENT">Employment</option>
          <option value="EQUITY">Equity</option>
          <option value="EARNINGS">Earnings</option>
        </select>
        <span className="text-[12px] text-[var(--muted)]">
          {loading ? 'Loading…' : `${filtered.length} items`}
        </span>
      </div>

      {proximity && (
        <div className="rounded border border-[var(--amber)]/40 bg-[var(--bg-panel)] px-2 py-1 text-[13px] text-[var(--amber)]">
          Event proximity: {proximity.name} in ~{proximity.hours.toFixed(1)}h (caution only — not a
          trade signal)
        </div>
      )}

      {error && <div className="text-[13px] text-[var(--red)]">{error}</div>}

      <div className="grid min-h-0 flex-1 grid-cols-1 gap-3 lg:grid-cols-[1fr_280px]">
        <div className="min-h-0 overflow-auto rounded border border-[var(--border)] bg-[var(--bg-panel)]">
          {filtered.length === 0 && !loading && (
            <p className="p-4 text-sm text-[var(--muted)]">
              No relevant news retrieved yet. Use Refresh feeds or wait for the 5-minute poll.
            </p>
          )}
          {filtered.map((it) => (
            <button
              key={it.news_id}
              type="button"
              onClick={() => setSelected(it)}
              className="flex w-full flex-col gap-0.5 border-b border-[var(--border)] px-3 py-2 text-left hover:bg-[var(--bg-elevated)]"
            >
              <div className="text-xs font-medium">{it.headline}</div>
              <div className="flex flex-wrap gap-2 text-[12px] text-[var(--muted)]">
                <span>{it.publisher}</span>
                <span>{fmtNy(it.published_at ?? it.first_observed_at)}</span>
                <span>{it.event_category}</span>
                <span>SPY {it.spy_relevance_score.toFixed(2)}</span>
                <span>{it.reliability}</span>
              </div>
            </button>
          ))}
        </div>

        <aside className="flex min-h-0 flex-col gap-3 overflow-auto">
          <section className="rounded border border-[var(--border)] bg-[var(--bg-panel)] p-2">
            <h2 className="mb-1 text-[12px] uppercase text-[var(--muted)]">Article</h2>
            {selected ? (
              <div className="space-y-2 text-[13px]">
                <p className="font-medium">{selected.headline}</p>
                <p className="text-[var(--muted)]">{selected.summary || 'Headline only / excerpt'}</p>
                <a
                  href={selected.source_url}
                  target="_blank"
                  rel="noreferrer"
                  className="text-[var(--accent)] underline"
                >
                  Open source
                </a>
                <p className="text-[12px] text-[var(--muted)]">
                  First observed {fmtNy(selected.first_observed_at)} · Published{' '}
                  {fmtNy(selected.published_at)}
                </p>
              </div>
            ) : (
              <p className="text-[13px] text-[var(--muted)]">Select a headline</p>
            )}
          </section>

          <section className="rounded border border-[var(--border)] bg-[var(--bg-panel)] p-2">
            <h2 className="mb-1 text-[12px] uppercase text-[var(--muted)]">
              Economic calendar
            </h2>
            {events.length === 0 ? (
              <p className="text-[13px] text-[var(--muted)]">No upcoming seeded events</p>
            ) : (
              events.map((ev) => (
                <div key={ev.event_id} className="mb-2 border-b border-[var(--border)] pb-2 text-[13px]">
                  <div className="font-medium">{ev.name}</div>
                  <div className="text-[var(--muted)]">
                    {fmtNy(ev.scheduled_at)} · {ev.release_status} · {ev.category}
                  </div>
                  <a
                    href={ev.official_url}
                    target="_blank"
                    rel="noreferrer"
                    className="text-[12px] text-[var(--accent)]"
                  >
                    Official source
                  </a>
                  {ev.consensus_value == null && (
                    <div className="text-[12px] text-[var(--muted)]">No consensus invented</div>
                  )}
                </div>
              ))
            )}
          </section>
        </aside>
      </div>
    </div>
  )
}
