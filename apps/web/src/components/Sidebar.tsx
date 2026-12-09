import {
  BookOpen,
  Brain,
  CandlestickChart,
  Clock,
  FlaskConical,
  Newspaper,
  Settings,
  Wallet,
  Waypoints,
} from 'lucide-react'
import { useMarketStore, type NavId } from '../store/marketStore'

const items: Array<{ id: NavId; label: string; icon: typeof CandlestickChart }> = [
  { id: 'terminal', label: 'Trading Terminal', icon: CandlestickChart },
  { id: 'options', label: 'Options Chain', icon: Waypoints },
  { id: 'ai', label: 'AI Intelligence', icon: Brain },
  { id: 'news', label: 'Market News', icon: Newspaper },
  { id: 'positions', label: 'Positions', icon: Wallet },
  { id: 'timemachine', label: 'Time Machine', icon: Clock },
  { id: 'strategies', label: 'Strategy Lab', icon: FlaskConical },
  { id: 'journal', label: 'Trading Journal', icon: BookOpen },
  { id: 'settings', label: 'Settings', icon: Settings },
]

export function Sidebar() {
  const nav = useMarketStore((s) => s.nav)
  const setNav = useMarketStore((s) => s.setNav)
  return (
    <aside className="flex w-48 shrink-0 flex-col border-r border-[var(--border)] bg-[var(--bg-panel)] py-2">
      {items.map(({ id, label, icon: Icon }) => (
        <button
          key={id}
          type="button"
          onClick={() => setNav(id)}
          className={`mx-1 flex items-center gap-2 rounded px-2 py-2 text-left text-xs ${
            nav === id
              ? 'bg-[var(--bg-elevated)] text-[var(--text)]'
              : 'text-[var(--muted)] hover:bg-[var(--bg)]'
          }`}
        >
          <Icon className="h-3.5 w-3.5 shrink-0" />
          {label}
        </button>
      ))}
    </aside>
  )
}
