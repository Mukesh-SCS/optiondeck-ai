import { useEffect, useState } from 'react'
import {
  clearCompanionHistory,
  fetchCompanionSettings,
  resetCompanionPosition,
  saveCompanionSettings,
} from '../../lib/api'
import type { CompanionSettings } from './types'

const defaults: CompanionSettings = {
  enabled: true,
  pet_name: 'Dash',
  display_mode: 'in_app',
  pet_size: 1,
  animation_speed: 1,
  movement_frequency: 0.4,
  always_on_top: false,
  click_through: false,
  reduced_motion: false,
  automatic_monitoring: true,
  premarket_monitoring: false,
  sleep_when_market_closes: true,
  call_research_alerts: true,
  put_research_alerts: true,
  exit_invalidation_alerts: true,
  risk_alerts: true,
  news_alerts: true,
  economic_event_alerts: true,
  notification_sounds: false,
  text_to_speech: false,
  alert_cooldown_seconds: 120,
  analysis_mode: 'inherit',
  max_cloud_requests_per_hour: 30,
}

function Toggle({
  label,
  checked,
  onChange,
  hint,
}: {
  label: string
  checked: boolean
  onChange: (v: boolean) => void
  hint?: string
}) {
  return (
    <label className="flex items-start gap-2 text-[12px]">
      <input
        type="checkbox"
        className="mt-0.5"
        checked={checked}
        onChange={(e) => onChange(e.target.checked)}
      />
      <span>
        <span className="text-[var(--text)]">{label}</span>
        {hint && <span className="mt-0.5 block text-[11px] text-[var(--muted)]">{hint}</span>}
      </span>
    </label>
  )
}

export function PetSettings() {
  const [form, setForm] = useState<CompanionSettings>(defaults)
  const [msg, setMsg] = useState('')
  const [busy, setBusy] = useState(false)

  useEffect(() => {
    void fetchCompanionSettings()
      .then(setForm)
      .catch(() => setMsg('Could not load companion settings'))
  }, [])

  const update = <K extends keyof CompanionSettings>(key: K, value: CompanionSettings[K]) => {
    setForm((f) => ({ ...f, [key]: value }))
  }

  const save = async () => {
    setBusy(true)
    setMsg('')
    try {
      const next = await saveCompanionSettings(form)
      setForm(next)
      setMsg('Companion settings saved')
    } catch (e) {
      setMsg(e instanceof Error ? e.message : 'Save failed')
    } finally {
      setBusy(false)
    }
  }

  return (
    <div className="space-y-4 text-[13px]">
      <p className="text-[var(--muted)]">
        Dash is an animated trading companion that observes the existing research engine. It does
        not place orders or invent prices.
      </p>
      <Toggle
        label="Enable Dash"
        checked={form.enabled}
        onChange={(v) => update('enabled', v)}
      />
      <label className="block text-[12px]">
        <span className="text-[var(--muted)]">Pet name</span>
        <input
          className="mt-1 w-full rounded border border-[var(--border)] bg-[var(--bg)] px-2 py-1.5"
          value={form.pet_name}
          onChange={(e) => update('pet_name', e.target.value)}
        />
      </label>
      <label className="block text-[12px]">
        <span className="text-[var(--muted)]">Display mode</span>
        <select
          className="mt-1 w-full rounded border border-[var(--border)] bg-[var(--bg)] px-2 py-1.5"
          value={form.display_mode}
          onChange={(e) => update('display_mode', e.target.value)}
        >
          <option value="in_app">In-app (Phase 1)</option>
          <option value="floating" disabled>
            Floating desktop (Phase 2)
          </option>
        </select>
      </label>
      <label className="block text-[12px]">
        <span className="text-[var(--muted)]">Pet size</span>
        <input
          type="range"
          min={0.6}
          max={1.8}
          step={0.1}
          className="mt-1 w-full"
          value={form.pet_size}
          onChange={(e) => update('pet_size', Number(e.target.value))}
        />
      </label>
      <Toggle
        label="Reduced motion"
        checked={form.reduced_motion}
        onChange={(v) => update('reduced_motion', v)}
      />
      <Toggle
        label="Automatic market monitoring"
        checked={form.automatic_monitoring}
        onChange={(v) => update('automatic_monitoring', v)}
      />
      <Toggle
        label="Premarket monitoring"
        checked={form.premarket_monitoring}
        onChange={(v) => update('premarket_monitoring', v)}
      />
      <Toggle
        label="Sleep when market closes"
        checked={form.sleep_when_market_closes}
        onChange={(v) => update('sleep_when_market_closes', v)}
      />
      <div className="grid gap-2 sm:grid-cols-2">
        <Toggle
          label="CALL research alerts"
          checked={form.call_research_alerts}
          onChange={(v) => update('call_research_alerts', v)}
        />
        <Toggle
          label="PUT research alerts"
          checked={form.put_research_alerts}
          onChange={(v) => update('put_research_alerts', v)}
        />
        <Toggle
          label="Exit / invalidation alerts"
          checked={form.exit_invalidation_alerts}
          onChange={(v) => update('exit_invalidation_alerts', v)}
        />
        <Toggle
          label="Risk alerts"
          checked={form.risk_alerts}
          onChange={(v) => update('risk_alerts', v)}
        />
        <Toggle
          label="News alerts"
          checked={form.news_alerts}
          onChange={(v) => update('news_alerts', v)}
          hint="Phase 2+ delivery channels"
        />
        <Toggle
          label="Economic event alerts"
          checked={form.economic_event_alerts}
          onChange={(v) => update('economic_event_alerts', v)}
        />
      </div>
      <label className="block text-[12px]">
        <span className="text-[var(--muted)]">Alert cooldown (seconds)</span>
        <input
          type="number"
          min={15}
          className="mt-1 w-full rounded border border-[var(--border)] bg-[var(--bg)] px-2 py-1.5"
          value={form.alert_cooldown_seconds}
          onChange={(e) => update('alert_cooldown_seconds', Number(e.target.value))}
        />
      </label>
      <div className="flex flex-wrap gap-2">
        <button
          type="button"
          className="rounded border border-[var(--border)] px-3 py-1.5 text-[12px]"
          disabled={busy}
          onClick={() => void save()}
        >
          Save companion settings
        </button>
        <button
          type="button"
          className="rounded border border-[var(--border)] px-3 py-1.5 text-[12px]"
          onClick={() =>
            void resetCompanionPosition().then(() => { window.dispatchEvent(new Event('dash-reset')); setMsg('Pet position reset') })
          }
        >
          Reset pet position
        </button>
        <button
          type="button"
          className="rounded border border-[var(--border)] px-3 py-1.5 text-[12px]"
          onClick={() =>
            void clearCompanionHistory().then(() => setMsg('Companion history cleared'))
          }
        >
          Clear companion history
        </button>
      </div>
      {msg && <p className="text-[12px] text-[var(--muted)]">{msg}</p>}
    </div>
  )
}
