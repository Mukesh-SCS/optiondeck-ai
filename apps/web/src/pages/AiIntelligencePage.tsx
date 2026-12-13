import { useCallback, useEffect, useState } from 'react'
import { AiSettingsPanel } from '../components/AiSettingsPanel'
import { useMarketStore } from '../store/marketStore'

export function AiIntelligencePage() {
  const aiAnalysis = useMarketStore((s) => s.aiAnalysis)
  const aiBusy = useMarketStore((s) => s.aiBusy)
  const aiStatus = useMarketStore((s) => s.aiStatus)
  const setAiAnalysis = useMarketStore((s) => s.setAiAnalysis)
  const setAiBusy = useMarketStore((s) => s.setAiBusy)
  const [intel, setIntel] = useState<Record<string, unknown> | null>(null)
  const [agentsMeta, setAgentsMeta] = useState<Record<string, unknown> | null>(null)
  const [showJson, setShowJson] = useState(false)
  const [tab, setTab] = useState<'workspace' | 'settings'>('workspace')

  const load = useCallback(async () => {
    try {
      const [i, a] = await Promise.all([
        fetch('/api/intelligence/current').then((r) => r.json()),
        fetch('/api/ai/agents').then((r) => r.json()),
      ])
      setIntel(i)
      setAgentsMeta(a)
    } catch {
      /* keep prior */
    }
  }, [])

  useEffect(() => {
    void load()
  }, [load])

  const runAnalyze = async () => {
    setAiBusy(true)
    try {
      const res = await fetch('/api/ai/analyze', { method: 'POST' }).then((r) => r.json())
      setAiAnalysis(res)
      await load()
    } catch (e) {
      setAiAnalysis({
        ok: false,
        error: e instanceof Error ? e.message : 'analyze failed',
        decision: 'BLOCKED',
      })
    } finally {
      setAiBusy(false)
    }
  }

  const agents = (aiAnalysis?.agents as Record<string, unknown>[] | undefined) ?? []
  const decision = (intel?.decision as Record<string, unknown> | undefined) ?? null
  const news = (intel?.news_headlines as Record<string, unknown>[] | undefined) ?? []
  const events = (intel?.upcoming_events as Record<string, unknown>[] | undefined) ?? []

  if (tab === 'settings') {
    return (
      <div className="flex h-full flex-col">
        <div className="flex gap-2 border-b border-[var(--border)] px-3 py-2 text-[11px]">
          <button type="button" onClick={() => setTab('workspace')}>
            Workspace
          </button>
          <button type="button" className="text-[var(--accent)]" onClick={() => setTab('settings')}>
            Settings
          </button>
        </div>
        <AiSettingsPanel />
      </div>
    )
  }

  return (
    <div className="flex h-full min-h-0 flex-col gap-3 overflow-auto p-3">
      <div className="flex flex-wrap items-center gap-2">
        <h1 className="text-base font-semibold">AI Intelligence</h1>
        <button
          type="button"
          disabled={aiBusy}
          onClick={() => void runAnalyze()}
          className="rounded bg-[var(--accent)] px-2 py-1 text-[11px] text-white disabled:opacity-50"
        >
          {aiBusy ? 'Running…' : 'Run analysis'}
        </button>
        <button type="button" className="text-[11px] text-[var(--muted)]" onClick={() => setTab('settings')}>
          Model settings
        </button>
        <span className="text-[10px] text-[var(--muted)]">
          {aiStatus?.provider ?? 'ollama'} · {aiStatus?.active_model ?? 'qwen3:4b-instruct'} ·{' '}
          {aiStatus?.connected ? 'connected' : 'unavailable'}
        </span>
      </div>

      <section className="rounded border border-[var(--border)] bg-[var(--bg-panel)] p-3">
        <h2 className="mb-1 text-[10px] uppercase text-[var(--muted)]">Unified research state</h2>
        <p className="text-sm font-semibold">
          {String(decision?.directional_state ?? '—')} · live eligibility{' '}
          <span className="text-[var(--amber)]">
            {String(decision?.live_options_eligibility ?? 'BLOCKED')}
          </span>
        </p>
        <p className="text-[11px] text-[var(--muted)]">
          Regime {String(decision?.market_regime ?? '—')} · Agents explain Rust — they do not replace
          it
        </p>
      </section>

      <div className="grid gap-3 md:grid-cols-2">
        {(['technical', 'news', 'macro', 'risk', 'supervisor'] as const).map((role) => {
          const hit = agents.find((a) => String(a.agent).toLowerCase().includes(role))
          const meta = ((agentsMeta?.roles as Record<string, unknown>[]) ?? []).find(
            (r) => r.id === role,
          )
          return (
            <section
              key={role}
              className="rounded border border-[var(--border)] bg-[var(--bg-panel)] p-3 text-[11px]"
            >
              <div className="mb-1 flex justify-between">
                <h3 className="font-medium capitalize">{role} agent</h3>
                <span className="text-[var(--muted)]">
                  {hit
                    ? String(hit.status ?? 'completed')
                    : String(meta?.status ?? 'idle')}
                </span>
              </div>
              {hit ? (
                <>
                  <p className="text-[var(--text)]">{String(hit.summary ?? '')}</p>
                  <p className="mt-1 text-[var(--muted)]">Bias: {String(hit.market_bias)}</p>
                  {Array.isArray(hit.rejected_claims) &&
                    (hit.rejected_claims as string[]).length > 0 && (
                      <ul className="mt-1 list-inside list-disc text-[var(--amber)]">
                        {(hit.rejected_claims as string[]).map((c) => (
                          <li key={c}>{c}</li>
                        ))}
                      </ul>
                    )}
                </>
              ) : (
                <p className="text-[var(--muted)]">
                  No result yet — run analysis (technical runs by default; others event-driven).
                </p>
              )}
            </section>
          )
        })}
      </div>

      <section className="rounded border border-[var(--border)] bg-[var(--bg-panel)] p-3 text-[11px]">
        <h2 className="mb-1 text-[10px] uppercase text-[var(--muted)]">Latest relevant news</h2>
        {news.length === 0 ? (
          <p className="text-[var(--muted)]">No stored headlines</p>
        ) : (
          <ul className="list-inside list-disc">
            {news.slice(0, 6).map((n) => (
              <li key={String(n.news_id)}>{String(n.headline)}</li>
            ))}
          </ul>
        )}
      </section>

      <section className="rounded border border-[var(--border)] bg-[var(--bg-panel)] p-3 text-[11px]">
        <h2 className="mb-1 text-[10px] uppercase text-[var(--muted)]">Upcoming events</h2>
        {events.length === 0 ? (
          <p className="text-[var(--muted)]">None</p>
        ) : (
          events.map((e) => (
            <div key={String(e.event_id)}>
              {String(e.name)} · {String(e.scheduled_at)}
            </div>
          ))
        )}
      </section>

      {aiAnalysis && (
        <p className="text-[10px] text-[var(--muted)]">
          Latency {String(aiAnalysis.latency_ms ?? '—')} ms · analyzed{' '}
          {String(aiAnalysis.analyzed_at ?? '—')}
        </p>
      )}

      <button
        type="button"
        className="text-[10px] text-[var(--accent)]"
        onClick={() => setShowJson((v) => !v)}
      >
        {showJson ? 'Hide' : 'Show'} developer JSON
      </button>
      {showJson && (
        <pre className="max-h-64 overflow-auto rounded border border-[var(--border)] bg-[var(--bg)] p-2 text-[10px] text-[var(--muted)]">
          {JSON.stringify({ aiAnalysis, intel, agentsMeta }, null, 2)}
        </pre>
      )}
    </div>
  )
}
