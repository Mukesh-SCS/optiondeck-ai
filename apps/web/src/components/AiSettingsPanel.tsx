import { useEffect, useState } from 'react'
import {
  clearGeminiApiKey,
  fetchAiSettings,
  fetchGeminiSecretStatus,
  saveAiSettings,
  saveGeminiApiKey,
  switchAiProvider,
  testAiConnection,
  testAiInference,
} from '../lib/api'
import { useMarketStore } from '../store/marketStore'
import type { AiSettings } from '../types'

const emptyForm = (): AiSettings => ({
  enabled: true,
  provider: 'ollama',
  model: 'qwen3:4b-instruct',
  gemini_model: 'gemini-flash-lite-latest',
  embedding_model: 'embeddinggemma:latest',
  base_url: 'http://127.0.0.1:11434',
  temperature: 0.1,
  timeout_seconds: 45,
  analysis_budget_seconds: 90,
  context_window: 4096,
  max_output_tokens: 2048,
  max_concurrent_requests: 2,
  automatic_analysis: false,
  cache_ttl_seconds: 120,
  analysis_mode: 'fast',
  cloud_opt_in: false,
  keep_alive: '5m',
})

export function AiSettingsPanel() {
  const aiSettings = useMarketStore((s) => s.aiSettings)
  const aiStatus = useMarketStore((s) => s.aiStatus)
  const setAiSettings = useMarketStore((s) => s.setAiSettings)
  const setAiStatus = useMarketStore((s) => s.setAiStatus)
  const [draft, setDraft] = useState<AiSettings | null>(null)
  const [latency, setLatency] = useState<number | null>(null)
  const [msg, setMsg] = useState<string>('')
  const [busy, setBusy] = useState(false)
  const [geminiKeyInput, setGeminiKeyInput] = useState('')
  const [geminiMeta, setGeminiMeta] = useState<{
    configured: boolean
    source: string
    masked: string
  } | null>(null)

  useEffect(() => {
    void fetchGeminiSecretStatus()
      .then(setGeminiMeta)
      .catch(() => setGeminiMeta(null))
  }, [])

  const form: AiSettings = {
    ...emptyForm(),
    ...(aiSettings ?? {}),
    ...(draft ?? {}),
  }

  if (!aiSettings && !draft) {
    return (
      <div className="p-4 text-sm text-[var(--muted)]">
        Loading AI settings…
        <button
          type="button"
          className="ml-2 underline"
          onClick={() => void fetchAiSettings().then(setAiSettings)}
        >
          Retry
        </button>
      </div>
    )
  }

  const generativeModels = (aiStatus?.models ?? []).filter((m) => !m.is_embedding)

  const update = <K extends keyof AiSettings>(key: K, value: AiSettings[K]) => {
    setDraft({ ...form, [key]: value })
  }

  const persist = async () => {
    setBusy(true)
    try {
      if (form.provider !== (aiSettings?.provider ?? 'ollama')) {
        await switchAiProvider(form.provider)
      }
      const saved = await saveAiSettings(form)
      setAiSettings(saved)
      setDraft(null)
      setMsg('Settings saved (applied without backend restart)')
      const status = await testAiConnection()
      setAiStatus(status)
    } catch (e) {
      setMsg(e instanceof Error ? e.message : 'Save failed')
    } finally {
      setBusy(false)
    }
  }

  const applySelectedProvider = async () => {
    // Dropdown changes are draft-only until applied — switch + persist so tests hit Gemini.
    await switchAiProvider(form.provider)
    const saved = await saveAiSettings(form)
    setAiSettings(saved)
    setDraft(null)
    return saved
  }

  const onTestConn = async () => {
    setBusy(true)
    try {
      await applySelectedProvider()
      const s = await testAiConnection(form.provider)
      setAiStatus(s)
      setMsg(
        s.connected
          ? `${s.provider} reachable${s.active_model ? ` · ${s.active_model}` : ''}`
          : s.message || `${form.provider} not reachable`,
      )
    } catch (e) {
      setMsg(e instanceof Error ? e.message : 'Connection test failed')
    } finally {
      setBusy(false)
    }
  }

  const onTestInfer = async () => {
    setBusy(true)
    try {
      await applySelectedProvider()
      const r = await testAiInference()
      setLatency(typeof r.latency_ms === 'number' ? r.latency_ms : null)
      setMsg(r.ok ? `Inference OK (${form.provider})` : String(r.error ?? 'Inference failed'))
      const s = await testAiConnection(form.provider)
      setAiStatus(s)
    } catch (e) {
      setMsg(e instanceof Error ? e.message : 'Inference test failed')
    } finally {
      setBusy(false)
    }
  }

  const onSaveGeminiKey = async () => {
    setBusy(true)
    try {
      const r = await saveGeminiApiKey(geminiKeyInput)
      setGeminiKeyInput('')
      setGeminiMeta({
        configured: Boolean(r.configured),
        source: String(r.source ?? 'credential_manager'),
        masked: String(r.masked ?? ''),
      })
      setMsg(r.ok ? 'Gemini API key stored securely (not returned to UI)' : String(r.error))
    } catch (e) {
      setMsg(e instanceof Error ? e.message : 'Failed to store Gemini key')
    } finally {
      setBusy(false)
    }
  }

  const onClearGeminiKey = async () => {
    setBusy(true)
    try {
      await clearGeminiApiKey()
      setGeminiMeta({ configured: false, source: 'none', masked: '' })
      setMsg('Gemini API key cleared')
    } catch (e) {
      setMsg(e instanceof Error ? e.message : 'Failed to clear Gemini key')
    } finally {
      setBusy(false)
    }
  }

  return (
    <div className="mx-auto max-w-2xl space-y-5 p-4 text-[13px]">
      <div>
        <h1 className="text-lg font-semibold">AI Providers</h1>
        <p className="mt-1 text-[12px] text-[var(--muted)]">
          Switch providers at runtime. Default analysis mode is Fast (one compact request). Deep mode
          runs specialists with a global deadline and circuit breaker — timeouts no longer chain for
          ~5 minutes.
        </p>
      </div>

      <label className="block text-[12px]">
        Provider
        <select
          className="mt-1 w-full rounded border border-[var(--border)] bg-[var(--bg)] px-2 py-1.5"
          value={form.provider}
          onChange={(e) => update('provider', e.target.value)}
        >
          <option value="ollama">Ollama (local)</option>
          <option value="gemini">Gemini (cloud, opt-in)</option>
          <option value="offline">Offline deterministic</option>
          <option value="openai" disabled>
            OpenAI (not implemented)
          </option>
        </select>
      </label>

      <label className="block text-[12px]">
        Analysis mode
        <select
          className="mt-1 w-full rounded border border-[var(--border)] bg-[var(--bg)] px-2 py-1.5"
          value={form.analysis_mode}
          onChange={(e) => update('analysis_mode', e.target.value)}
        >
          <option value="offline">Offline — immediate Rust summary</option>
          <option value="fast">Fast — one compact LLM request (default)</option>
          <option value="specialist">Specialist — relevant agents only</option>
          <option value="deep">Deep — full specialists + supervisor</option>
        </select>
      </label>

      {form.provider === 'ollama' && (
        <>
          <label className="block text-[12px]">
            Ollama model
            <select
              className="mt-1 w-full rounded border border-[var(--border)] bg-[var(--bg)] px-2 py-1.5"
              value={form.model}
              onChange={(e) => update('model', e.target.value)}
            >
              {generativeModels.length === 0 && (
                <option value={form.model}>{form.model}</option>
              )}
              {generativeModels.map((m) => (
                <option key={m.name} value={m.name}>
                  {m.name}
                  {m.parameter_size ? ` (${m.parameter_size})` : ''}
                </option>
              ))}
            </select>
          </label>
          <label className="block text-[12px]">
            Ollama base URL
            <input
              className="mt-1 w-full rounded border border-[var(--border)] bg-[var(--bg)] px-2 py-1.5"
              value={form.base_url}
              onChange={(e) => update('base_url', e.target.value)}
            />
          </label>
        </>
      )}

      {form.provider === 'gemini' && (
        <div className="space-y-3 rounded border border-[var(--border)] bg-[var(--panel)] p-3">
          <label className="block text-[12px]">
            Gemini model
            <input
              className="mt-1 w-full rounded border border-[var(--border)] bg-[var(--bg)] px-2 py-1.5"
              value={form.gemini_model}
              onChange={(e) => {
                update('gemini_model', e.target.value)
                update('model', e.target.value)
              }}
              placeholder="gemini-flash-lite-latest"
            />
          </label>
          <label className="flex items-start gap-2 text-[12px]">
            <input
              type="checkbox"
              className="mt-1"
              checked={form.cloud_opt_in}
              onChange={(e) => update('cloud_opt_in', e.target.checked)}
            />
            <span>
              Opt in to cloud analysis. Market evidence (symbol, indicators, news headlines already in
              the local DB) will be sent to Google Gemini. Journal, account, and credential data are
              never included.
            </span>
          </label>
          <div className="text-[12px] text-[var(--muted)]">
            Key status:{' '}
            {geminiMeta?.configured || aiStatus?.gemini_key?.configured
              ? `configured (${geminiMeta?.source ?? aiStatus?.gemini_key?.source}) · ${
                  geminiMeta?.masked ?? aiStatus?.gemini_key?.masked
                }`
              : 'not configured'}
          </div>
          <label className="block text-[12px]">
            Gemini API key (stored in OS credential manager; never returned to the UI)
            <input
              type="password"
              autoComplete="off"
              className="mt-1 w-full rounded border border-[var(--border)] bg-[var(--bg)] px-2 py-1.5"
              value={geminiKeyInput}
              onChange={(e) => setGeminiKeyInput(e.target.value)}
              placeholder="Paste key to store securely"
            />
          </label>
          <div className="flex flex-wrap gap-2">
            <button
              type="button"
              disabled={busy || !geminiKeyInput.trim()}
              onClick={() => void onSaveGeminiKey()}
              className="rounded bg-[var(--accent)] px-3 py-1.5 text-[12px] text-white disabled:opacity-50"
            >
              Store key
            </button>
            <button
              type="button"
              disabled={busy}
              onClick={() => void onClearGeminiKey()}
              className="rounded border border-[var(--border)] px-3 py-1.5 text-[12px]"
            >
              Clear key
            </button>
          </div>
        </div>
      )}

      <div className="grid grid-cols-2 gap-3">
        <label className="block text-[12px]">
          Temperature
          <input
            type="number"
            step="0.05"
            min={0}
            max={1}
            className="mt-1 w-full rounded border border-[var(--border)] bg-[var(--bg)] px-2 py-1.5"
            value={form.temperature}
            onChange={(e) => update('temperature', Number(e.target.value))}
          />
        </label>
        <label className="block text-[12px]">
          Concurrent requests (restart backend after saving)
          <select className="mt-1 w-full rounded border border-[var(--border)] bg-[var(--bg)] p-2"
            value={form.max_concurrent_requests}
            onChange={e => update('max_concurrent_requests', Number(e.target.value))}>
            {[1, 2, 3, 4].map(n => <option key={n} value={n}>{n}</option>)}
          </select>
        </label>
        <label className="block text-[12px]">
          Per-request timeout (s)
          <input
            type="number"
            min={5}
            className="mt-1 w-full rounded border border-[var(--border)] bg-[var(--bg)] px-2 py-1.5"
            value={form.timeout_seconds}
            onChange={(e) => update('timeout_seconds', Number(e.target.value))}
          />
        </label>
        <label className="block text-[12px]">
          Analysis budget (s)
          <input
            type="number"
            min={10}
            className="mt-1 w-full rounded border border-[var(--border)] bg-[var(--bg)] px-2 py-1.5"
            value={form.analysis_budget_seconds}
            onChange={(e) => update('analysis_budget_seconds', Number(e.target.value))}
          />
        </label>
        <label className="block text-[12px]">
          Max output tokens
          <input
            type="number"
            min={64}
            className="mt-1 w-full rounded border border-[var(--border)] bg-[var(--bg)] px-2 py-1.5"
            value={form.max_output_tokens}
            onChange={(e) => update('max_output_tokens', Number(e.target.value))}
          />
        </label>
        {form.provider === 'ollama' && (
          <label className="block text-[12px]">
            Context window (Ollama num_ctx)
            <input
              type="number"
              min={1024}
              className="mt-1 w-full rounded border border-[var(--border)] bg-[var(--bg)] px-2 py-1.5"
              value={form.context_window}
              onChange={(e) => update('context_window', Number(e.target.value))}
            />
          </label>
        )}
        <label className="flex items-end gap-2 text-[12px]">
          <input
            type="checkbox"
            checked={form.automatic_analysis}
            onChange={(e) => update('automatic_analysis', e.target.checked)}
          />
          Automatic analysis
        </label>
      </div>

      {draft && draft.provider !== (aiSettings?.provider ?? 'ollama') && (
        <p className="rounded border border-[var(--amber)]/50 bg-[var(--bg-panel)] px-3 py-2 text-[12px] text-[var(--amber)]">
          Provider changed to <strong>{form.provider}</strong> but not applied yet. Click{' '}
          <strong>Save</strong> or <strong>Test Connection</strong> to activate it (server is still
          on {aiSettings?.provider ?? 'ollama'}).
        </p>
      )}

      <div className="rounded border border-[var(--border)] bg-[var(--bg)] p-3 text-[12px]">
        <div>
          Selected: <span className="text-[var(--text)]">{form.provider}</span>
          {form.provider === 'gemini' ? ` · ${form.gemini_model}` : ` · ${form.model}`}
        </div>
        <div>
          Last test:{' '}
          <span className={aiStatus?.connected ? 'text-[var(--green)]' : 'text-[var(--red)]'}>
            {aiStatus?.connected ? 'connected' : 'disconnected'}
          </span>{' '}
          · {aiStatus?.provider ?? '—'}
        </div>
        <div className="text-[var(--muted)]">{aiStatus?.base_url}</div>
        <div className="mt-1">Active model: {aiStatus?.active_model ?? '—'}</div>
        <div>Mode: {form.analysis_mode}</div>
        {latency != null && <div>Last inference latency: {latency} ms</div>}
      </div>

      <div className="flex flex-wrap gap-2">
        <button
          type="button"
          disabled={busy}
          onClick={() => void persist()}
          className="rounded bg-[var(--accent)] px-3 py-1.5 text-[12px] text-white disabled:opacity-50"
        >
          Save
        </button>
        <button
          type="button"
          disabled={busy}
          onClick={() => void onTestConn()}
          className="rounded border border-[var(--border)] px-3 py-1.5 text-[12px]"
        >
          Test Connection
        </button>
        <button
          type="button"
          disabled={busy}
          onClick={() => void onTestInfer()}
          className="rounded border border-[var(--border)] px-3 py-1.5 text-[12px]"
        >
          Test Inference
        </button>
      </div>
      {msg && <p className="text-[12px] text-[var(--amber)]">{msg}</p>}
    </div>
  )
}
