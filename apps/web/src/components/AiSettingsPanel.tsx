import { useState } from 'react'
import {
  fetchAiSettings,
  saveAiSettings,
  testAiConnection,
  testAiInference,
} from '../lib/api'
import { useMarketStore } from '../store/marketStore'
import type { AiSettings } from '../types'

export function AiSettingsPanel() {
  const aiSettings = useMarketStore((s) => s.aiSettings)
  const aiStatus = useMarketStore((s) => s.aiStatus)
  const setAiSettings = useMarketStore((s) => s.setAiSettings)
  const setAiStatus = useMarketStore((s) => s.setAiStatus)
  const [draft, setDraft] = useState<AiSettings | null>(null)
  const [latency, setLatency] = useState<number | null>(null)
  const [msg, setMsg] = useState<string>('')
  const [busy, setBusy] = useState(false)

  const form = draft ?? aiSettings
  if (!form) {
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
      const saved = await saveAiSettings(form)
      setAiSettings(saved)
      setDraft(null)
      setMsg('Settings saved (applied without backend restart)')
    } catch (e) {
      setMsg(e instanceof Error ? e.message : 'Save failed')
    } finally {
      setBusy(false)
    }
  }

  const onTestConn = async () => {
    setBusy(true)
    try {
      const s = await testAiConnection()
      setAiStatus(s)
      setMsg(s.message)
    } catch (e) {
      setMsg(e instanceof Error ? e.message : 'Connection test failed')
    } finally {
      setBusy(false)
    }
  }

  const onTestInfer = async () => {
    setBusy(true)
    try {
      const r = await testAiInference()
      setLatency(typeof r.latency_ms === 'number' ? r.latency_ms : null)
      setMsg(r.ok ? 'Inference OK' : String(r.error ?? 'Inference failed'))
    } catch (e) {
      setMsg(e instanceof Error ? e.message : 'Inference test failed')
    } finally {
      setBusy(false)
    }
  }

  return (
    <div className="mx-auto max-w-xl space-y-4 p-4">
      <h1 className="text-lg font-semibold">AI Settings</h1>
      <p className="text-xs text-[var(--muted)]">
        Default generative model: qwen3:4b-instruct. embeddinggemma is for embeddings only.
        Settings persist in data/ai_settings.json.
      </p>

      <label className="block text-xs">
        Provider
        <select
          className="mt-1 w-full rounded border border-[var(--border)] bg-[var(--bg)] px-2 py-1.5"
          value={form.provider}
          onChange={(e) => update('provider', e.target.value)}
        >
          <option value="ollama">ollama</option>
          <option value="openai" disabled>
            openai (disabled)
          </option>
          <option value="gemini" disabled>
            gemini (disabled)
          </option>
        </select>
      </label>

      <label className="block text-xs">
        Default model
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

      <label className="block text-xs">
        Embedding model
        <input
          className="mt-1 w-full rounded border border-[var(--border)] bg-[var(--bg)] px-2 py-1.5"
          value={form.embedding_model}
          onChange={(e) => update('embedding_model', e.target.value)}
        />
      </label>

      <div className="grid grid-cols-2 gap-3">
        <label className="block text-xs">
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
        <label className="block text-xs">
          Timeout (seconds)
          <input
            type="number"
            min={5}
            className="mt-1 w-full rounded border border-[var(--border)] bg-[var(--bg)] px-2 py-1.5"
            value={form.timeout_seconds}
            onChange={(e) => update('timeout_seconds', Number(e.target.value))}
          />
        </label>
        <label className="block text-xs">
          Context window
          <input
            type="number"
            min={1024}
            className="mt-1 w-full rounded border border-[var(--border)] bg-[var(--bg)] px-2 py-1.5"
            value={form.context_window}
            onChange={(e) => update('context_window', Number(e.target.value))}
          />
        </label>
        <label className="flex items-end gap-2 text-xs">
          <input
            type="checkbox"
            checked={form.automatic_analysis}
            onChange={(e) => update('automatic_analysis', e.target.checked)}
          />
          Automatic analysis
        </label>
      </div>

      <div className="rounded border border-[var(--border)] bg-[var(--bg)] p-3 text-xs">
        <div>
          Ollama:{' '}
          <span className={aiStatus?.connected ? 'text-[var(--green)]' : 'text-[var(--red)]'}>
            {aiStatus?.connected ? 'connected' : 'disconnected'}
          </span>
        </div>
        <div className="text-[var(--muted)]">{aiStatus?.base_url}</div>
        <div className="mt-1">Active: {aiStatus?.active_model ?? form.model}</div>
        {latency != null && <div>Last inference latency: {latency} ms</div>}
        <div className="mt-2 text-[var(--muted)]">
          Installed generative models:{' '}
          {generativeModels.map((m) => m.name).join(', ') || 'unknown'}
        </div>
      </div>

      <div className="flex flex-wrap gap-2">
        <button
          type="button"
          disabled={busy}
          onClick={() => void persist()}
          className="rounded bg-[var(--accent)] px-3 py-1.5 text-xs text-white disabled:opacity-50"
        >
          Save
        </button>
        <button
          type="button"
          disabled={busy}
          onClick={() => void onTestConn()}
          className="rounded border border-[var(--border)] px-3 py-1.5 text-xs"
        >
          Test Connection
        </button>
        <button
          type="button"
          disabled={busy}
          onClick={() => void onTestInfer()}
          className="rounded border border-[var(--border)] px-3 py-1.5 text-xs"
        >
          Test Inference
        </button>
      </div>
      {msg && <p className="text-xs text-[var(--amber)]">{msg}</p>}
    </div>
  )
}
