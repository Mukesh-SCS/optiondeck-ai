import { useEffect, useState } from 'react'
import {
  analyzeMarket,
  fetchDecision,
  fetchRiskStatus,
  fetchSkillsStatus,
  fetchTradePlans,
} from '../lib/api'
import { useMarketStore } from '../store/marketStore'

type Evidence = { text?: string; kind?: string } | string

function evidenceText(e: Evidence): string {
  return typeof e === 'string' ? e : e.text ?? ''
}

export function RightPanel() {
  const snapshot = useMarketStore((s) => s.snapshot)
  const overlays = useMarketStore((s) => s.overlays)
  const toggleOverlay = useMarketStore((s) => s.toggleOverlay)
  const aiAnalysis = useMarketStore((s) => s.aiAnalysis)
  const aiBusy = useMarketStore((s) => s.aiBusy)
  const setAiAnalysis = useMarketStore((s) => s.setAiAnalysis)
  const setAiBusy = useMarketStore((s) => s.setAiBusy)
  const ind = snapshot?.indicators

  const [decision, setDecision] = useState<Record<string, unknown> | null>(null)
  const [skills, setSkills] = useState<Record<string, unknown> | null>(null)
  const [plans, setPlans] = useState<Record<string, unknown> | null>(null)
  const [risk, setRisk] = useState<Record<string, unknown> | null>(null)
  const [showDevJson, setShowDevJson] = useState(false)

  const refreshResearch = async () => {
    try {
      const [d, sk, tp, rs] = await Promise.all([
        fetchDecision(),
        fetchSkillsStatus(),
        fetchTradePlans(),
        fetchRiskStatus(),
      ])
      setDecision(d)
      setSkills(sk)
      setPlans(tp)
      setRisk(rs)
    } catch {
      /* keep prior panel state */
    }
  }

  useEffect(() => {
    void refreshResearch()
    const id = window.setInterval(() => void refreshResearch(), 15_000)
    return () => window.clearInterval(id)
  }, [snapshot?.quote?.price, snapshot?.regime])

  const runAi = async () => {
    setAiBusy(true)
    try {
      const res = await analyzeMarket()
      setAiAnalysis(res)
      await refreshResearch()
    } catch (e) {
      setAiAnalysis({
        ok: false,
        error: e instanceof Error ? e.message : 'AI request failed',
        decision: 'BLOCKED',
        note: 'Quantitative research continues when Ollama fails',
      })
      await refreshResearch()
    } finally {
      setAiBusy(false)
    }
  }

  const directional = String(decision?.directional_state ?? '—')
  const regime = String(decision?.market_regime ?? snapshot?.regime ?? '—')
  const eligibility = String(decision?.live_options_eligibility ?? 'BLOCKED')
  const callSetup = decision?.call_setup as Record<string, unknown> | undefined
  const putSetup = decision?.put_setup as Record<string, unknown> | undefined
  const planList = (plans?.plans as Record<string, unknown>[] | undefined) ?? []
  const plan = planList[0]
  const supporting = (decision?.supporting_evidence as Evidence[] | undefined) ?? []
  const contradicting = (decision?.contradicting_evidence as Evidence[] | undefined) ?? []
  const riskReasons =
    (decision?.risk_reasons as string[] | undefined) ??
    (risk?.reasons as string[] | undefined) ??
    []
  const pipeline = (skills?.pipeline as Record<string, unknown> | undefined) ?? {}
  const entry = decision?.entry as Record<string, unknown> | undefined
  const triggerTs = callSetup?.trigger_candle_time ?? putSetup?.trigger_candle_time
  const signalAge =
    typeof triggerTs === 'number'
      ? `${Math.max(0, Math.floor(Date.now() / 1000 - triggerTs))}s`
      : '—'

  const ollamaText = extractOllamaExplanation(aiAnalysis)

  return (
    <aside className="flex w-80 shrink-0 flex-col gap-3 overflow-y-auto border-l border-[var(--border)] bg-[var(--bg-panel)] p-3">
      <section>
        <h2 className="mb-1 text-[11px] uppercase tracking-wider text-[var(--muted)]">
          Research decision
        </h2>
        <div className="text-sm font-medium">{directional}</div>
        <p className="mt-1 text-[11px] text-[var(--muted)]">Regime: {regime}</p>
        <p className="text-[11px] text-[var(--amber)]">
          Live options eligibility: {eligibility}
        </p>
      </section>

      <section>
        <h2 className="mb-1 text-[11px] uppercase tracking-wider text-[var(--muted)]">
          Skill workflow
        </h2>
        <ol className="space-y-1 text-[11px]">
          {(
            [
              ['Market Data', pipeline.market_data],
              ['Scanner', pipeline.scanner],
              ['Entry', pipeline.entry],
              ['Exit Plan', pipeline.exit_plan],
              ['Risk', pipeline.risk],
            ] as const
          ).map(([label, status]) => (
            <li key={label} className="flex justify-between gap-2">
              <span>{label}</span>
              <span className="tabular-nums text-[var(--muted)]">{fmtStatus(status)}</span>
            </li>
          ))}
        </ol>
      </section>

      <SetupBlock title="CALL research setup" setup={callSetup} />
      <SetupBlock title="PUT research setup" setup={putSetup} />

      <section>
        <h2 className="mb-1 text-[11px] uppercase tracking-wider text-[var(--muted)]">
          Confirmation
        </h2>
        <p className="text-xs">
          Status: {String(entry?.state ?? '—')} · Age: {signalAge}
        </p>
        {triggerTs != null && (
          <p className="text-[11px] text-[var(--muted)]">Trigger time: {String(triggerTs)}</p>
        )}
      </section>

      <EvidenceList title="Supporting evidence" items={supporting} tone="support" />
      <EvidenceList title="Contradicting evidence" items={contradicting} tone="contra" />

      <section>
        <h2 className="mb-1 text-[11px] uppercase tracking-wider text-[var(--muted)]">
          Underlying research plan
        </h2>
        {plan ? (
          <div className="space-y-1 text-xs">
            <p>
              Invalidation:{' '}
              <span className="tabular-nums">{fmt(plan.structural_invalidation as number)}</span>
            </p>
            <p>
              Targets:{' '}
              {Array.isArray(plan.hypothetical_targets)
                ? (plan.hypothetical_targets as number[]).map(fmt).join(' · ')
                : '—'}
            </p>
            <p className="text-[10px] text-[var(--muted)]">
              Underlying levels only — not options premium targets
            </p>
          </div>
        ) : (
          <p className="text-xs text-[var(--muted)]">No plan ready</p>
        )}
      </section>

      <section>
        <h2 className="mb-1 text-[11px] uppercase tracking-wider text-[var(--muted)]">
          Risk rejection reasons
        </h2>
        {riskReasons.length === 0 ? (
          <p className="text-xs text-[var(--muted)]">None reported</p>
        ) : (
          <ul className="list-inside list-disc text-[11px] text-[var(--amber)]">
            {riskReasons.map((r) => (
              <li key={r}>{r}</li>
            ))}
          </ul>
        )}
      </section>

      <section>
        <h2 className="mb-1 text-[11px] uppercase tracking-wider text-[var(--muted)]">
          Indicators
        </h2>
        <div className="grid grid-cols-2 gap-x-3 gap-y-1 text-xs tabular-nums">
          <div>EMA9 {fmt(ind?.ema9)}</div>
          <div>EMA21 {fmt(ind?.ema21)}</div>
          <div>EMA50 {fmt(ind?.ema50)}</div>
          <div>VWAP {fmt(ind?.vwap)}</div>
          <div>RSI14 {fmt(ind?.rsi14)}</div>
          <div>ATR14 {fmt(ind?.atr14)}</div>
        </div>
      </section>

      <section>
        <h2 className="mb-1 text-[11px] uppercase tracking-wider text-[var(--muted)]">
          Overlay toggles
        </h2>
        <div className="flex flex-wrap gap-1">
          {(Object.keys(overlays) as Array<keyof typeof overlays>).map((k) => (
            <button
              key={k}
              type="button"
              onClick={() => toggleOverlay(k)}
              className={`rounded border px-2 py-0.5 text-[11px] ${
                overlays[k]
                  ? 'border-[var(--accent)] text-[var(--text)]'
                  : 'border-[var(--border)] text-[var(--muted)]'
              }`}
            >
              {k}
            </button>
          ))}
        </div>
      </section>

      <section>
        <div className="mb-1 flex items-center justify-between">
          <h2 className="text-[11px] uppercase tracking-wider text-[var(--muted)]">
            Ollama explanation
          </h2>
          <button
            type="button"
            disabled={aiBusy}
            onClick={() => void runAi()}
            className="rounded bg-[var(--accent)] px-2 py-1 text-[11px] text-white disabled:opacity-50"
          >
            {aiBusy ? 'Running…' : 'Explain'}
          </button>
        </div>
        <p className="max-h-32 overflow-auto whitespace-pre-wrap text-[11px] text-[var(--muted)]">
          {ollamaText || 'No explanation yet — deterministic research does not wait on AI.'}
        </p>
        <button
          type="button"
          className="mt-2 text-[10px] text-[var(--accent)]"
          onClick={() => setShowDevJson((v) => !v)}
        >
          {showDevJson ? 'Hide' : 'Show'} developer JSON
        </button>
        {showDevJson && (
          <pre className="mt-1 max-h-40 overflow-auto whitespace-pre-wrap rounded border border-[var(--border)] bg-[var(--bg)] p-2 text-[10px] text-[var(--muted)]">
            {JSON.stringify({ decision, plans, risk, aiAnalysis }, null, 2)}
          </pre>
        )}
      </section>
    </aside>
  )
}

function SetupBlock({
  title,
  setup,
}: {
  title: string
  setup?: Record<string, unknown>
}) {
  if (!setup) {
    return (
      <section>
        <h2 className="mb-1 text-[11px] uppercase tracking-wider text-[var(--muted)]">{title}</h2>
        <p className="text-xs text-[var(--muted)]">None</p>
      </section>
    )
  }
  return (
    <section>
      <h2 className="mb-1 text-[11px] uppercase tracking-wider text-[var(--muted)]">{title}</h2>
      <div className="text-xs">
        <p className="font-medium">
          {String(setup.strategy_id)} · {String(setup.direction)}
        </p>
        <p className="text-[var(--muted)]">
          {String(setup.setup_state)} / {String(setup.lifecycle)}
        </p>
        <p className="text-[10px] text-[var(--amber)]">
          Invalidation: {String(setup.invalidation_condition ?? '—')}
        </p>
      </div>
    </section>
  )
}

function EvidenceList({
  title,
  items,
  tone,
}: {
  title: string
  items: Evidence[]
  tone: 'support' | 'contra'
}) {
  return (
    <section>
      <h2 className="mb-1 text-[11px] uppercase tracking-wider text-[var(--muted)]">{title}</h2>
      {items.length === 0 ? (
        <p className="text-xs text-[var(--muted)]">None</p>
      ) : (
        <ul
          className={`list-inside list-disc text-[11px] ${
            tone === 'contra' ? 'text-[var(--amber)]' : 'text-[var(--muted)]'
          }`}
        >
          {items.slice(0, 6).map((e, i) => (
            <li key={`${evidenceText(e)}-${i}`}>{evidenceText(e)}</li>
          ))}
        </ul>
      )}
    </section>
  )
}

function fmt(v?: number | null) {
  return v != null && Number.isFinite(v) ? v.toFixed(2) : '—'
}

function fmtStatus(v: unknown): string {
  if (typeof v === 'boolean') return v ? 'OK' : '—'
  if (v == null) return '—'
  return String(v)
}

function extractOllamaExplanation(ai: Record<string, unknown> | null): string {
  if (!ai) return ''
  const det = ai.deterministic as Record<string, unknown> | undefined
  const agents = ai.agents as Record<string, unknown> | undefined
  const pieces: string[] = []
  if (typeof ai.summary === 'string') pieces.push(ai.summary)
  if (agents) {
    for (const v of Object.values(agents)) {
      if (typeof v === 'string') pieces.push(v)
      else if (v && typeof v === 'object' && 'analysis' in (v as object)) {
        pieces.push(String((v as { analysis: unknown }).analysis))
      }
    }
  }
  if (typeof ai.error === 'string') {
    pieces.push(`AI unavailable: ${ai.error}. Deterministic engine still active.`)
  }
  if (det && pieces.length === 0) {
    pieces.push('Deterministic decision computed; Ollama explanation not available.')
  }
  return pieces.filter(Boolean).join('\n\n')
}
