import { useEffect, useState, type ReactNode } from 'react'
import { AiSettingsPanel } from '../components/AiSettingsPanel'
import { PetSettings } from '../components/companion/PetSettings'
import { fetchDiagnostics, fetchHealth, clearAiCache } from '../lib/api'
import { useMarketStore, type NavId } from '../store/marketStore'
import type { Timeframe } from '../types'
import { cn } from '../utils/cn'

type Section =
  | 'general'
  | 'appearance'
  | 'market'
  | 'ai'
  | 'performance'
  | 'agents'
  | 'companion'
  | 'trading'
  | 'notifications'
  | 'storage'
  | 'diagnostics'
  | 'about'

const SECTIONS: Array<{ id: Section; label: string; group: string }> = [
  { id: 'general', label: 'General', group: 'Application' },
  { id: 'appearance', label: 'Appearance', group: 'Application' },
  { id: 'market', label: 'Market Data', group: 'Market' },
  { id: 'ai', label: 'AI Providers', group: 'AI' },
  { id: 'performance', label: 'AI Performance', group: 'AI' },
  { id: 'agents', label: 'Agent Management', group: 'AI' },
  { id: 'companion', label: 'Dash Companion', group: 'AI' },
  { id: 'trading', label: 'Trading and Risk', group: 'Trading' },
  { id: 'notifications', label: 'Notifications', group: 'Trading' },
  { id: 'storage', label: 'Storage', group: 'System' },
  { id: 'diagnostics', label: 'Diagnostics', group: 'System' },
  { id: 'about', label: 'About and Updates', group: 'System' },
]

const PAGE_OPTIONS: Array<{ id: NavId; label: string }> = [
  { id: 'terminal', label: 'Trading Terminal' },
  { id: 'ai', label: 'AI Intelligence' },
  { id: 'news', label: 'Market News' },
  { id: 'settings', label: 'Settings' },
]

function Field({
  label,
  children,
  hint,
}: {
  label: string
  children: ReactNode
  hint?: string
}) {
  return (
    <label className="block text-[12px]">
      <span className="text-[var(--muted)]">{label}</span>
      <div className="mt-1">{children}</div>
      {hint && <p className="mt-1 text-[13px] text-[var(--muted)]">{hint}</p>}
    </label>
  )
}

const inputClass =
  'w-full rounded border border-[var(--border)] bg-[var(--bg)] px-2 py-1.5 text-[13px]'

export function SettingsPage() {
  const [section, setSection] = useState<Section>('general')
  const [health, setHealth] = useState<Record<string, unknown> | null>(null)
  const [diag, setDiag] = useState<Record<string, unknown> | null>(null)
  const [msg, setMsg] = useState('')
  const [busy, setBusy] = useState(false)

  const startupPage = useMarketStore((s) => s.startupPage)
  const setStartupPage = useMarketStore((s) => s.setStartupPage)
  const timeframe = useMarketStore((s) => s.timeframe)
  const setTimeframe = useMarketStore((s) => s.setTimeframe)
  const defaultInstrument = useMarketStore((s) => s.defaultInstrument)
  const setDefaultInstrument = useMarketStore((s) => s.setDefaultInstrument)
  const marketTimezone = useMarketStore((s) => s.marketTimezone)
  const setMarketTimezone = useMarketStore((s) => s.setMarketTimezone)
  const theme = useMarketStore((s) => s.theme)
  const setTheme = useMarketStore((s) => s.setTheme)
  const density = useMarketStore((s) => s.density)
  const setDensity = useMarketStore((s) => s.setDensity)
  const fontScale = useMarketStore((s) => s.fontScale)
  const setFontScale = useMarketStore((s) => s.setFontScale)
  const startMaximized = useMarketStore((s) => s.startMaximized)
  const setStartMaximized = useMarketStore((s) => s.setStartMaximized)
  const sidebarCollapsed = useMarketStore((s) => s.sidebarCollapsed)
  const setSidebarCollapsed = useMarketStore((s) => s.setSidebarCollapsed)
  const alertPrefs = useMarketStore((s) => s.alertPrefs)
  const setAlertPrefs = useMarketStore((s) => s.setAlertPrefs)
  const aiSettings = useMarketStore((s) => s.aiSettings)
  const restoreDefaults = useMarketStore((s) => s.restoreDefaults)
  const persistWorkspace = useMarketStore((s) => s.persistWorkspace)

  useEffect(() => {
    if (section === 'diagnostics' || section === 'about' || section === 'storage') {
      void fetchHealth().then(setHealth).catch(() => setHealth(null))
      void fetchDiagnostics().then(setDiag).catch(() => setDiag(null))
    }
  }, [section])

  const onClearCache = async () => {
    if (!window.confirm('Clear AI analysis cache file only? Research databases will be kept.')) {
      return
    }
    setBusy(true)
    try {
      const r = await clearAiCache()
      setMsg(r.ok ? 'AI cache cleared' : String(r.error ?? 'Failed'))
      const d = await fetchDiagnostics()
      setDiag(d)
    } catch (e) {
      setMsg(e instanceof Error ? e.message : 'Clear failed')
    } finally {
      setBusy(false)
    }
  }

  let groups: string[] = []
  for (const s of SECTIONS) {
    if (!groups.includes(s.group)) groups.push(s.group)
  }

  return (
    <div className="flex h-full min-h-0">
      <nav className="w-48 shrink-0 overflow-auto border-r border-[var(--border)] bg-[var(--bg-panel)] p-2">
        <h1 className="mb-3 px-2 text-[15px] font-semibold">Settings</h1>
        {groups.map((g) => (
          <div key={g} className="mb-3">
            <div className="px-2 pb-1 text-[12px] uppercase tracking-wide text-[var(--muted)]">
              {g}
            </div>
            {SECTIONS.filter((s) => s.group === g).map((s) => (
              <button
                key={s.id}
                type="button"
                onClick={() => setSection(s.id)}
                className={cn(
                  'mb-0.5 w-full rounded px-2 py-1.5 text-left text-[12px]',
                  section === s.id
                    ? 'bg-[var(--bg-elevated)] text-[var(--text)]'
                    : 'text-[var(--muted)] hover:bg-[var(--bg)]',
                )}
              >
                {s.label}
              </button>
            ))}
          </div>
        ))}
      </nav>

      <div className="min-w-0 flex-1 overflow-auto p-4">
        {section === 'general' && (
          <div className="mx-auto max-w-xl space-y-4">
            <h2 className="text-[16px] font-semibold">General</h2>
            <Field label="Default instrument">
              <input
                className={inputClass}
                value={defaultInstrument}
                onChange={(e) => setDefaultInstrument(e.target.value)}
              />
            </Field>
            <Field label="Startup page" hint="Restored after desktop restart (AppData-backed).">
              <select
                className={inputClass}
                value={startupPage}
                onChange={(e) => setStartupPage(e.target.value as NavId)}
              >
                {PAGE_OPTIONS.map((p) => (
                  <option key={p.id} value={p.id}>
                    {p.label}
                  </option>
                ))}
              </select>
            </Field>
            <Field label="Market timezone">
              <select
                className={inputClass}
                value={marketTimezone}
                onChange={(e) => setMarketTimezone(e.target.value)}
              >
                <option value="America/New_York">America/New_York</option>
                <option value="UTC">UTC</option>
              </select>
            </Field>
            <Field label="Default chart timeframe">
              <select
                className={inputClass}
                value={timeframe}
                onChange={(e) => setTimeframe(e.target.value as Timeframe)}
              >
                {(['1m', '5m', '15m', '30m', '1h', '1d'] as Timeframe[]).map((tf) => (
                  <option key={tf} value={tf}>
                    {tf}
                  </option>
                ))}
              </select>
            </Field>
            <label className="flex items-center gap-2 text-[12px]">
              <input
                type="checkbox"
                checked={startMaximized}
                onChange={(e) => setStartMaximized(e.target.checked)}
              />
              Prefer maximized window (desktop shell reads this preference on next launch)
            </label>
            <p className="text-[12px] text-[var(--muted)]">
              Language packs are prepared for a later release; UI is English only.
            </p>
            <button
              type="button"
              className="rounded border border-[var(--border)] px-3 py-1.5 text-[12px]"
              onClick={() => {
                persistWorkspace()
                setMsg('Workspace preferences saved')
              }}
            >
              Save workspace now
            </button>
          </div>
        )}

        {section === 'appearance' && (
          <div className="mx-auto max-w-xl space-y-4">
            <h2 className="text-[16px] font-semibold">Appearance</h2>
            <Field label="Theme">
              <select
                className={inputClass}
                value={theme}
                onChange={(e) => setTheme(e.target.value as 'dark' | 'light')}
              >
                <option value="dark">Dark</option>
                <option value="light">Light</option>
              </select>
            </Field>
            <Field label="Interface density">
              <select
                className={inputClass}
                value={density}
                onChange={(e) =>
                  setDensity(e.target.value as 'comfortable' | 'compact')
                }
              >
                <option value="comfortable">Comfortable</option>
                <option value="compact">Compact</option>
              </select>
            </Field>
            <Field label="Font scaling">
              <select
                className={inputClass}
                value={fontScale}
                onChange={(e) => setFontScale(e.target.value as 'sm' | 'md' | 'lg')}
              >
                <option value="sm">Small (13px)</option>
                <option value="md">Medium (14px)</option>
                <option value="lg">Large (15px)</option>
              </select>
            </Field>
            <label className="flex items-center gap-2 text-[12px]">
              <input
                type="checkbox"
                checked={sidebarCollapsed}
                onChange={(e) => setSidebarCollapsed(e.target.checked)}
              />
              Collapse navigation sidebar
            </label>
            <button
              type="button"
              className="rounded border border-[var(--amber)] px-3 py-1.5 text-[12px] text-[var(--amber)]"
              onClick={() => {
                if (window.confirm('Reset appearance and layout preferences to defaults?')) {
                  restoreDefaults()
                  setMsg('Defaults restored')
                }
              }}
            >
              Restore layout defaults
            </button>
          </div>
        )}

        {section === 'market' && (
          <div className="mx-auto max-w-xl space-y-4">
            <h2 className="text-[16px] font-semibold">Market Data</h2>
            <p className="text-[12px] text-[var(--muted)]">
              Active provider is Yahoo Finance (delayed / unofficial). Authenticated feeds are not
              configured. Live options quotes remain unavailable.
            </p>
            <div className="rounded border border-[var(--border)] bg-[var(--bg-panel)] p-3 text-[12px]">
              <div>
                Provider:{' '}
                {String(
                  (diag?.market as Record<string, unknown> | undefined)?.provider ?? 'yahoo',
                )}
              </div>
              <div>
                Poll interval:{' '}
                {String(
                  (diag?.market as Record<string, unknown> | undefined)?.poll_interval_seconds ??
                    '—',
                )}
                s
              </div>
              <div>
                Mode:{' '}
                {String((diag?.market as Record<string, unknown> | undefined)?.mode ?? '—')}
              </div>
              <div className="mt-2 text-[var(--amber)]">
                Provider quality is never labeled verified LIVE for Yahoo.
              </div>
            </div>
            <button
              type="button"
              className="rounded border border-[var(--border)] px-3 py-1.5 text-[12px]"
              onClick={() =>
                void fetchHealth()
                  .then(setHealth)
                  .then(() => setMsg('Market health refreshed'))
              }
            >
              Refresh provider health
            </button>
          </div>
        )}

        {section === 'ai' && <AiSettingsPanel />}

        {section === 'performance' && (
          <div className="mx-auto max-w-xl space-y-4">
            <h2 className="text-[16px] font-semibold">AI Performance</h2>
            <p className="text-[12px] text-[var(--muted)]">
              Analysis mode, timeouts, context window and output tokens are configured under AI
              Providers. Defaults: Fast mode, 45s per request, 90s global budget, concurrency 1.
            </p>
            <div className="rounded border border-[var(--border)] bg-[var(--bg-panel)] p-3 text-[12px] space-y-1">
              <div>Mode: {aiSettings?.analysis_mode ?? 'fast'}</div>
              <div>Timeout: {aiSettings?.timeout_seconds ?? '—'}s</div>
              <div>Budget: {aiSettings?.analysis_budget_seconds ?? '—'}s</div>
              <div>Context: {aiSettings?.context_window ?? '—'}</div>
              <div>Max output: {aiSettings?.max_output_tokens ?? '—'}</div>
              <div>Concurrency: {aiSettings?.max_concurrent_requests ?? 1}</div>
              <div>Cache TTL: {aiSettings?.cache_ttl_seconds ?? '—'}s</div>
              <div>Cloud opt-in: {aiSettings?.cloud_opt_in ? 'yes' : 'no'}</div>
            </div>
            <p className="text-[12px] text-[var(--muted)]">
              Edit these values in the AI Providers section, then Save.
            </p>
          </div>
        )}

        {section === 'agents' && (
          <div className="mx-auto max-w-xl space-y-4">
            <h2 className="text-[16px] font-semibold">Agent Management</h2>
            <p className="text-[12px] text-[var(--muted)]">
              Roles: technical, news, macro, risk, supervisor. Fast mode combines evidence into one
              request. Specialist/Deep select roles from triggers. Live options eligibility stays
              BLOCKED regardless of agent output.
            </p>
            <ul className="space-y-2 text-[12px]">
              {['technical', 'news', 'macro', 'risk', 'supervisor'].map((role) => (
                <li
                  key={role}
                  className="rounded border border-[var(--border)] bg-[var(--bg-panel)] px-3 py-2"
                >
                  <div className="font-medium capitalize">{role}</div>
                  <div className="text-[var(--muted)]">
                    Enabled via analysis mode / triggers · Manual test on AI Intelligence page
                  </div>
                </li>
              ))}
            </ul>
          </div>
        )}

        {section === 'companion' && (
          <div className="mx-auto max-w-xl space-y-4">
            <h2 className="text-[16px] font-semibold">Dash Companion</h2>
            <PetSettings />
          </div>
        )}

        {section === 'trading' && (
          <div className="mx-auto max-w-xl space-y-4">
            <h2 className="text-[16px] font-semibold">Trading and Risk</h2>
            <div className="rounded border border-[var(--amber)]/40 bg-[var(--bg-panel)] p-3 text-[12px]">
              Research mode is active. Live brokerage execution is disabled. Paper ledger and
              configurable risk budgets land in the next feature pass — changing settings here
              cannot bypass missing options quotes or strategy validation.
            </div>
            <Field label="Trading mode">
              <input className={inputClass} value="research" disabled />
            </Field>
            <Field label="Live execution">
              <input className={inputClass} value="disabled" disabled />
            </Field>
          </div>
        )}

        {section === 'notifications' && (
          <div className="mx-auto max-w-xl space-y-4">
            <h2 className="text-[16px] font-semibold">Notifications</h2>
            {(
              [
                ['signalConfirmed', 'New research signal'],
                ['signalInvalidated', 'Signal invalidation'],
                ['signalExpired', 'Signal expiration'],
                ['provider', 'Data provider failure'],
                ['ollama', 'AI provider failure'],
                ['risk', 'Risk / eligibility warning'],
              ] as const
            ).map(([key, label]) => (
              <label key={key} className="flex items-center gap-2 text-[12px]">
                <input
                  type="checkbox"
                  checked={alertPrefs[key]}
                  onChange={(e) => setAlertPrefs({ [key]: e.target.checked })}
                />
                {label}
              </label>
            ))}
            <p className="text-[12px] text-[var(--muted)]">
              Notification sounds are not enabled yet.
            </p>
          </div>
        )}

        {section === 'storage' && (
          <div className="mx-auto max-w-xl space-y-4">
            <h2 className="text-[16px] font-semibold">Storage</h2>
            <div className="rounded border border-[var(--border)] bg-[var(--bg-panel)] p-3 text-[12px] space-y-1">
              <div>Data directory: {String(diag?.data_dir ?? health?.data_dir ?? '—')}</div>
              <div>
                Tracked files size:{' '}
                {typeof diag?.storage_bytes === 'number'
                  ? `${(diag.storage_bytes / 1024).toFixed(1)} KB`
                  : '—'}
              </div>
              <div>Forward-test log: {String(diag?.forward_test_log ?? '—')}</div>
            </div>
            <button
              type="button"
              disabled={busy}
              onClick={() => void onClearCache()}
              className="rounded border border-[var(--border)] px-3 py-1.5 text-[12px] disabled:opacity-50"
            >
              Clear AI cache file
            </button>
            <p className="text-[12px] text-[var(--muted)]">
              Journal export / backup-restore controls will appear when the paper ledger ships.
              Destructive DB wipes are intentionally unavailable.
            </p>
          </div>
        )}

        {section === 'diagnostics' && (
          <div className="mx-auto max-w-xl space-y-4">
            <h2 className="text-[16px] font-semibold">Diagnostics</h2>
            <pre className="overflow-auto rounded border border-[var(--border)] bg-[var(--bg)] p-3 text-[13px] leading-relaxed">
              {JSON.stringify(diag ?? health ?? { loading: true }, null, 2)}
            </pre>
            <button
              type="button"
              className="rounded border border-[var(--border)] px-3 py-1.5 text-[12px]"
              onClick={() => {
                const blob = new Blob(
                  [JSON.stringify({ diagnostics: diag, health }, null, 2)],
                  { type: 'application/json' },
                )
                const url = URL.createObjectURL(blob)
                const a = document.createElement('a')
                a.href = url
                a.download = 'optiondesk-diagnostics.json'
                a.click()
                URL.revokeObjectURL(url)
              }}
            >
              Export sanitized diagnostic report
            </button>
          </div>
        )}

        {section === 'about' && (
          <div className="mx-auto max-w-xl space-y-4">
            <h2 className="text-[16px] font-semibold">About and Updates</h2>
            <div className="flex items-center gap-3">
              <img src="/favicon.png" alt="" width={64} height={64} className="rounded" />
              <div>
                <div className="text-[16px] font-semibold">OptionDesk AI</div>
                <div className="text-[12px] text-[var(--muted)]">
                  Version {String(diag?.version ?? health?.version ?? '—')} · git{' '}
                  {String(diag?.git_sha ?? 'unknown')}
                </div>
              </div>
            </div>
            <p className="text-[12px] text-[var(--muted)]">
              Private GitHub repository — automatic update checks require authenticated access and
              are not embedded with a personal access token. Check releases manually when you have
              access.
            </p>
            <a
              className="text-[12px] text-[var(--accent)] underline"
              href="https://github.com/Mukesh-SCS/optiondeck-ai"
              target="_blank"
              rel="noreferrer"
            >
              GitHub repository
            </a>
          </div>
        )}

        {msg && <p className="mt-4 text-[12px] text-[var(--amber)]">{msg}</p>}
      </div>
    </div>
  )
}
