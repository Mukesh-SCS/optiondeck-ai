import { useState } from 'react'
import { analyzeMarket } from '../../lib/api'
import { useMarketStore } from '../../store/marketStore'
import { cn } from '../../utils/cn'

type Evidence = { text?: string; kind?: string } | string

function evidenceText(e: Evidence): string {
  return typeof e === 'string' ? e : e.text ?? ''
}

function fmt(v?: number | null | unknown) {
  const n = typeof v === 'number' ? v : Number(v)
  return Number.isFinite(n) ? n.toFixed(2) : '—'
}

function ageLabel(iso?: string | null, unix?: number | null) {
  if (typeof unix === 'number' && Number.isFinite(unix)) {
    return `${Math.max(0, Math.floor(Date.now() / 1000 - unix))}s`
  }
  if (!iso) return '—'
  const t = Date.parse(iso)
  if (!Number.isFinite(t)) return '—'
  return `${Math.max(0, Math.floor((Date.now() - t) / 1000))}s`
}

export function DecisionWorkspace() {
  const snapshot = useMarketStore((s) => s.snapshot)
  const decision = useMarketStore((s) => s.decision)
  const skills = useMarketStore((s) => s.skills)
  const plans = useMarketStore((s) => s.plans)
  const risk = useMarketStore((s) => s.risk)
  const mtf = useMarketStore((s) => s.mtf)
  const aiAnalysis = useMarketStore((s) => s.aiAnalysis)
  const aiBusy = useMarketStore((s) => s.aiBusy)
  const aiStatus = useMarketStore((s) => s.aiStatus)
  const setAiAnalysis = useMarketStore((s) => s.setAiAnalysis)
  const setAiBusy = useMarketStore((s) => s.setAiBusy)
  const rightWidth = useMarketStore((s) => s.rightWidth)
  const [showDevJson, setShowDevJson] = useState(false)
  const [skillOpen, setSkillOpen] = useState<string | null>(null)

  const directional = String(decision?.directional_state ?? 'WAIT')
  const regime = String(decision?.market_regime ?? snapshot?.regime ?? '—')
  const eligibility = String(decision?.live_options_eligibility ?? 'BLOCKED')
  const callSetup = decision?.call_setup as Record<string, unknown> | undefined
  const putSetup = decision?.put_setup as Record<string, unknown> | undefined
  const entry = decision?.entry as Record<string, unknown> | undefined
  const entryNote =
    entry != null
      ? `${String(entry.state ?? '—')}${entry.note != null ? ` — ${String(entry.note)}` : ''}`
      : null
  const planList = (plans?.plans as Record<string, unknown>[] | undefined) ?? []
  const plan = planList[0]
  const supporting = (decision?.supporting_evidence as Evidence[] | undefined) ?? []
  const contradicting = (decision?.contradicting_evidence as Evidence[] | undefined) ?? []
  const riskReasons =
    (decision?.risk_reasons as string[] | undefined) ??
    (risk?.reasons as string[] | undefined) ??
    []
  const missing = (decision?.missing_requirements as string[] | undefined) ?? []
  const pipeline = (skills?.pipeline as Record<string, unknown> | undefined) ?? {}
  const evaluatedAt = String(decision?.evaluated_at ?? snapshot?.research_evaluated_at ?? '')
  const dataTs = String(decision?.data_timestamp ?? '')

  const runAi = async () => {
    setAiBusy(true)
    try {
      setAiAnalysis(await analyzeMarket())
    } catch (e) {
      setAiAnalysis({
        ok: false,
        error: e instanceof Error ? e.message : 'AI request failed',
        decision: 'BLOCKED',
        note: 'Quantitative research continues when Ollama fails',
      })
    } finally {
      setAiBusy(false)
    }
  }

  return (
    <aside
      className="flex shrink-0 flex-col gap-3 overflow-y-auto border-l border-[var(--border)] bg-[var(--bg-panel)] p-3"
      style={{ width: rightWidth }}
    >
      <section>
        <h2 className="mb-1 text-[12px] uppercase tracking-wider text-[var(--muted)]">
          Research decision
        </h2>
        <div
          className={cn(
            'text-lg font-semibold',
            directional.includes('CALL') && 'text-[var(--green)]',
            directional.includes('PUT') && 'text-[var(--red)]',
            directional === 'WAIT' && 'text-[var(--amber)]',
            directional === 'BLOCKED' && 'text-[var(--muted)]',
          )}
        >
          {directional}
        </div>
        <p className="mt-1 text-[13px] text-[var(--muted)]">Regime: {regime}</p>
        <p className="text-[13px] text-[var(--amber)]">
          Live options eligibility: {eligibility}
        </p>
        <p className="text-[12px] text-[var(--muted)]">
          Directional research ≠ live options advice. BLOCKED eligibility does not erase
          historical setups.
        </p>
        {entryNote && (
          <p className="mt-1 text-[13px] text-[var(--amber)]">Entry: {entryNote}</p>
        )}
        <p className="text-[12px] text-[var(--muted)]">
          Analysis age {ageLabel(evaluatedAt)} · data {ageLabel(dataTs)}
        </p>
        {decision?.conflict_explanation != null && (
          <p className="mt-1 text-[13px] text-[var(--amber)]">
            {String(decision.conflict_explanation)}
          </p>
        )}
      </section>

      <MtfPanel mtf={mtf} />

      <section>
        <h2 className="mb-1 text-[12px] uppercase tracking-wider text-[var(--muted)]">
          Trader Skill workflow
        </h2>
        <ol className="space-y-1 text-[13px]">
          {(
            [
              ['Market Context', 'market_data', 'Implemented'],
              ['Trader Scanner', 'scanner', 'Implemented'],
              ['Trader Entry', 'entry', 'Implemented'],
              ['Trader Exit', 'exit_plan', 'Implemented'],
              ['Trader Risk', 'risk', 'Implemented'],
              ['Trader News', 'news', 'M2-D'],
              ['Time Machine', 'timemachine', 'M2-E'],
              ['Trader Budget', 'budget', 'Later'],
            ] as const
          ).map(([label, key, status]) => {
            const exec = pipeline[key]
            const open = skillOpen === key
            return (
              <li key={key}>
                <button
                  type="button"
                  className="flex w-full justify-between gap-2 text-left hover:text-[var(--text)]"
                  onClick={() => setSkillOpen(open ? null : key)}
                >
                  <span>{label}</span>
                  <span className="tabular-nums text-[var(--muted)]">
                    {status === 'Implemented' ? fmtExec(exec) : status}
                  </span>
                </button>
                {open && status === 'Implemented' && (
                  <pre className="mt-1 max-h-28 overflow-auto rounded border border-[var(--border)] bg-[var(--bg)] p-1.5 text-[12px] text-[var(--muted)]">
                    {JSON.stringify(exec ?? { status: 'no runtime result yet' }, null, 2)}
                  </pre>
                )}
              </li>
            )
          })}
        </ol>
        <p className="mt-1 text-[12px] text-[var(--muted)]">
          Registry availability ≠ successful execution. Values above are runtime pipeline results.
        </p>
      </section>

      <SetupBlock title="CALL research setup" setup={callSetup} />
      <SetupBlock title="PUT research setup" setup={putSetup} />

      <EvidenceList title="Supporting evidence" items={supporting} tone="support" />
      <EvidenceList title="Contradicting evidence" items={contradicting} tone="contra" />

      <section>
        <h2 className="mb-1 text-[12px] uppercase tracking-wider text-[var(--muted)]">
          Underlying research plan
        </h2>
        {plan ? (
          <div className="space-y-1 text-xs">
            <p>
              Entry ref:{' '}
              <span className="tabular-nums">{fmt(plan.reference_entry_price)}</span>
            </p>
            <p>
              Invalidation:{' '}
              <span className="tabular-nums text-[var(--amber)]">
                {fmt(plan.structural_invalidation)}
              </span>
            </p>
            <p>
              Targets:{' '}
              {Array.isArray(plan.hypothetical_targets)
                ? (plan.hypothetical_targets as number[]).map(fmt).join(' · ')
                : '—'}
            </p>
            <p className="text-[12px] text-[var(--muted)]">
              R:R {fmt(plan.reward_to_risk)} · immutable initial levels · not options premium
            </p>
          </div>
        ) : (
          <p className="text-xs text-[var(--muted)]">No confirmed plan</p>
        )}
      </section>

      <section>
        <h2 className="mb-1 text-[12px] uppercase tracking-wider text-[var(--muted)]">
          Risk / eligibility
        </h2>
        {riskReasons.length === 0 && missing.length === 0 ? (
          <p className="text-xs text-[var(--muted)]">No rejection reasons reported</p>
        ) : (
          <ul className="list-inside list-disc text-[13px] text-[var(--amber)]">
            {[...riskReasons, ...missing].map((r) => (
              <li key={r}>{r}</li>
            ))}
          </ul>
        )}
      </section>

      <AiExplanation
        aiAnalysis={aiAnalysis}
        aiStatus={aiStatus}
        aiBusy={aiBusy}
        onRun={() => void runAi()}
        showDevJson={showDevJson}
        setShowDevJson={setShowDevJson}
        decision={decision}
        plans={plans}
        risk={risk}
      />
    </aside>
  )
}

function mapMtfSlice(
  label: string,
  slice: Record<string, unknown> | null | undefined,
  missing: string[],
  alignedInsufficient: boolean,
) {
  if (!slice) {
    const hint =
      missing.find((m) => {
        const n = label.replace('h', '').replace('m', '')
        return m.includes(label) || m.startsWith(`${n}m`)
      }) ?? (alignedInsufficient ? missing[0] : undefined)
    return {
      label,
      bias: '—',
      insufficient: true,
      unavailable: true,
      reason: hint,
      completed_candle_time: null as number | null,
    }
  }
  const bias = slice.direction_bias ?? slice.bias
  return {
    label,
    bias: bias != null ? String(bias) : '—',
    insufficient: false,
    completed_candle_time:
      (slice.last_completed_time as number | undefined) ??
      (slice.completed_candle_time as number | undefined) ??
      null,
    regime: slice.regime,
    note: slice.note,
  }
}

function MtfPanel({ mtf }: { mtf: Record<string, unknown> | null }) {
  const frames =
    (mtf?.frames as Record<string, unknown>[] | undefined) ??
    (mtf?.timeframes as Record<string, unknown>[] | undefined) ??
    []
  const missing = Array.isArray(mtf?.missing)
    ? (mtf?.missing as string[])
    : []
  const alignedInsufficient = Boolean(mtf?.insufficient)

  const rows =
    frames.length > 0
      ? frames
      : [
          { label: '1h', sliceKey: 'hour' },
          { label: '15m', sliceKey: 'm15' },
          { label: '5m', sliceKey: 'm5' },
          { label: '1m', sliceKey: 'm1' },
        ].map((x) =>
          mapMtfSlice(
            x.label,
            mtf?.[x.sliceKey] as Record<string, unknown> | null | undefined,
            missing,
            alignedInsufficient,
          ),
        )

  return (
    <section>
      <h2 className="mb-1 text-[12px] uppercase tracking-wider text-[var(--muted)]">
        Multi-timeframe context
      </h2>
      <div className="grid grid-cols-2 gap-1 text-[13px]">
        {rows.slice(0, 4).map((row, i) => {
          const r = row as Record<string, unknown>
          const label = String(r.label ?? r.timeframe ?? r.key ?? i)
          const bias = String(r.bias ?? r.trend ?? r.state ?? r.direction ?? '—')
          const ts = r.completed_candle_time ?? r.candle_time ?? r.as_of
          const rowMissing = Boolean(r.insufficient || r.unavailable || r.missing)
          const reason = r.reason != null ? String(r.reason) : null
          return (
            <div
              key={label}
              className="rounded border border-[var(--border)] bg-[var(--bg)] px-2 py-1"
            >
              <div className="flex justify-between">
                <span className="text-[var(--muted)]">{label}</span>
                <span
                  className={cn(
                    rowMissing && 'text-[var(--muted)]',
                    !rowMissing && /bull/i.test(bias) && 'text-[var(--green)]',
                    !rowMissing && /bear/i.test(bias) && 'text-[var(--red)]',
                  )}
                >
                  {rowMissing ? 'Unavailable' : bias}
                </span>
              </div>
              {ts != null && !rowMissing && (
                <div className="text-[12px] text-[var(--muted)]">bar {String(ts)}</div>
              )}
              {rowMissing && reason && (
                <div className="text-[12px] text-[var(--muted)]">{reason}</div>
              )}
            </div>
          )
        })}
      </div>
      {!mtf && (
        <p className="mt-1 text-[12px] text-[var(--muted)]">MTF payload not loaded yet</p>
      )}
    </section>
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
        <h2 className="mb-1 text-[12px] uppercase tracking-wider text-[var(--muted)]">{title}</h2>
        <p className="text-xs text-[var(--muted)]">None developing</p>
      </section>
    )
  }
  return (
    <section>
      <h2 className="mb-1 text-[12px] uppercase tracking-wider text-[var(--muted)]">{title}</h2>
      <div className="text-xs">
        <p className="font-medium">
          {String(setup.strategy_id)} · {String(setup.direction)}
        </p>
        <p className="text-[var(--muted)]">
          {String(setup.setup_state)} / {String(setup.lifecycle)}
        </p>
        <p className="text-[12px] text-[var(--amber)]">
          Invalidation: {prettyInvalidation(String(setup.invalidation_condition ?? '—'))}
        </p>
        <p className="text-[12px] text-[var(--muted)]">
          Trigger {String(setup.trigger_candle_time ?? '—')} · close{' '}
          {fmt(setup.trigger_close)} · {String(setup.signal_id ?? '')}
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
      <h2 className="mb-1 text-[12px] uppercase tracking-wider text-[var(--muted)]">{title}</h2>
      {items.length === 0 ? (
        <p className="text-xs text-[var(--muted)]">None</p>
      ) : (
        <ul
          className={cn(
            'list-inside list-disc text-[13px]',
            tone === 'contra' ? 'text-[var(--amber)]' : 'text-[var(--muted)]',
          )}
        >
          {items.slice(0, 6).map((e, i) => (
            <li key={`${evidenceText(e)}-${i}`}>{evidenceText(e)}</li>
          ))}
        </ul>
      )}
    </section>
  )
}

function AiExplanation({
  aiAnalysis,
  aiStatus,
  aiBusy,
  onRun,
  showDevJson,
  setShowDevJson,
  decision,
  plans,
  risk,
}: {
  aiAnalysis: Record<string, unknown> | null
  aiStatus: { connected?: boolean; active_model?: string; provider?: string } | null
  aiBusy: boolean
  onRun: () => void
  showDevJson: boolean
  setShowDevJson: (v: boolean) => void
  decision: Record<string, unknown> | null
  plans: Record<string, unknown> | null
  risk: Record<string, unknown> | null
}) {
  const structured = structureAi(aiAnalysis)
  return (
    <section>
      <div className="mb-1 flex items-center justify-between">
        <h2 className="text-[12px] uppercase tracking-wider text-[var(--muted)]">
          AI explanation
        </h2>
        <button
          type="button"
          disabled={aiBusy}
          onClick={onRun}
          className="rounded bg-[var(--accent)] px-2 py-1 text-[13px] text-white disabled:opacity-50"
        >
          {aiBusy ? 'Running…' : 'Explain'}
        </button>
      </div>
      <p className="text-[12px] text-[var(--muted)]">
        {aiStatus?.provider ?? 'ollama'} · {aiStatus?.active_model ?? 'qwen3:4b-instruct'} ·{' '}
        {aiStatus?.connected ? 'connected' : 'unavailable'}
      </p>
      {!aiStatus?.connected && (
        <p className="mt-1 text-[13px] text-[var(--amber)]">
          Ollama unavailable — quantitative engine continues without AI.
        </p>
      )}
      <div className="mt-2 space-y-2 text-[13px]">
        {structured.map((s) => (
          <div key={s.title}>
            <div className="text-[12px] uppercase text-[var(--muted)]">{s.title}</div>
            <p className="whitespace-pre-wrap text-[var(--text)]">{s.body}</p>
          </div>
        ))}
        {structured.length === 0 && (
          <p className="text-[var(--muted)]">No explanation yet.</p>
        )}
      </div>
      <button
        type="button"
        className="mt-2 text-[12px] text-[var(--accent)]"
        onClick={() => setShowDevJson(!showDevJson)}
      >
        {showDevJson ? 'Hide' : 'Show'} developer JSON
      </button>
      {showDevJson && (
        <pre className="mt-1 max-h-40 overflow-auto whitespace-pre-wrap rounded border border-[var(--border)] bg-[var(--bg)] p-2 text-[12px] text-[var(--muted)]">
          {JSON.stringify({ decision, plans, risk, aiAnalysis }, null, 2)}
        </pre>
      )}
    </section>
  )
}

function structureAi(ai: Record<string, unknown> | null): Array<{ title: string; body: string }> {
  if (!ai) return []
  const out: Array<{ title: string; body: string }> = []
  const push = (title: string, body: unknown) => {
    if (body == null) return
    const text = typeof body === 'string' ? body : JSON.stringify(body, null, 2)
    if (text && text !== '{}' && text !== '[]') out.push({ title, body: text })
  }
  if (ai.error) push('Unavailable', `AI unavailable: ${String(ai.error)}`)
  push('Market summary', ai.summary ?? ai.market_summary)
  push('Directional bias', ai.directional_bias ?? ai.decision ?? ai.bias)
  push('Supporting evidence', ai.supporting_evidence ?? ai.supports)
  push('Contradicting evidence', ai.contradicting_evidence ?? ai.contradicts)
  push('Uncertainties', ai.uncertainties ?? ai.risks)
  push('Research plan', ai.plan_explanation ?? ai.research_plan)
  push('Risk explanation', ai.risk_explanation)
  const agents = ai.agents as Record<string, unknown> | undefined
  if (agents) {
    for (const [k, v] of Object.entries(agents)) {
      if (typeof v === 'string') push(k, v)
      else if (v && typeof v === 'object' && 'analysis' in v) {
        push(k, (v as { analysis: unknown }).analysis)
      }
    }
  }
  if (ai.latency_ms != null) push('Latency', `${String(ai.latency_ms)} ms`)
  if (ai.cache_hit != null) push('Cache', ai.cache_hit ? 'hit' : 'miss')
  if (out.length === 0 && ai.deterministic) {
    push('Note', 'Deterministic decision computed; Ollama explanation not available.')
  }
  return out
}

function fmtExec(v: unknown): string {
  if (typeof v === 'boolean') return v ? 'OK' : '—'
  if (v && typeof v === 'object' && 'status' in v) return String((v as { status: unknown }).status)
  if (v == null) return '—'
  return String(v)
}

/** Round float noise in invalidation strings like "OR high 724.52001953125". */
function prettyInvalidation(s: string): string {
  return s.replace(/(\d+\.\d{6,})/g, (m) => {
    const n = Number(m)
    return Number.isFinite(n) ? n.toFixed(2) : m
  })
}
