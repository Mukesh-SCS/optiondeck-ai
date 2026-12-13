import { useState } from 'react'
import { companionChat } from '../../lib/api'

export function PetChatPanel({ onClose }: { onClose: () => void }) {
  const [input, setInput] = useState('')
  const [busy, setBusy] = useState(false)
  const [log, setLog] = useState<Array<{ role: 'me' | 'dash'; text: string }>>([
    {
      role: 'dash',
      text: 'Ask about SPY setups, risk blocks, or why I am waiting. I only use engine evidence.',
    },
  ])

  const send = async () => {
    const msg = input.trim()
    if (!msg || busy) return
    setInput('')
    setLog((l) => [...l, { role: 'me', text: msg }])
    setBusy(true)
    try {
      const res = await companionChat(msg)
      const reply = String(res.reply ?? 'No reply')
      setLog((l) => [...l, { role: 'dash', text: reply }])
    } catch (e) {
      setLog((l) => [
        ...l,
        { role: 'dash', text: `Chat unavailable: ${e instanceof Error ? e.message : String(e)}` },
      ])
    } finally {
      setBusy(false)
    }
  }

  return (
    <div className="dash-chat" role="dialog" aria-label="Dash chat">
      <div className="flex items-center justify-between text-[11px] text-[var(--muted)]">
        <span>Dash chat · Level 1</span>
        <button type="button" className="text-[var(--text)]" onClick={onClose}>
          Close
        </button>
      </div>
      <div className="dash-chat-log">
        {log.map((row, i) => (
          <div key={i} className={`dash-chat-row ${row.role === 'me' ? 'me' : ''}`}>
            {row.text}
          </div>
        ))}
      </div>
      <div className="flex gap-1">
        <input
          className="min-w-0 flex-1 rounded border border-[var(--border)] bg-[var(--bg)] px-2 py-1 text-[11px]"
          value={input}
          placeholder="What is SPY doing?"
          onChange={(e) => setInput(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === 'Enter') void send()
          }}
        />
        <button
          type="button"
          className="rounded border border-[var(--border)] px-2 text-[11px]"
          disabled={busy}
          onClick={() => void send()}
        >
          Ask
        </button>
      </div>
    </div>
  )
}
