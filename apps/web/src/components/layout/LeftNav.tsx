import {
  BookOpen,
  Brain,
  CandlestickChart,
  ChevronLeft,
  ChevronRight,
  Clock,
  FlaskConical,
  Newspaper,
  Settings,
  Wallet,
  Waypoints,
} from 'lucide-react'
import { useMarketStore, type NavId } from '../../store/marketStore'
import { cn } from '../../utils/cn'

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

export function LeftNav() {
  const nav = useMarketStore((s) => s.nav)
  const setNav = useMarketStore((s) => s.setNav)
  const collapsed = useMarketStore((s) => s.sidebarCollapsed)
  const setCollapsed = useMarketStore((s) => s.setSidebarCollapsed)

  return (
    <aside
      className={cn(
        'flex shrink-0 flex-col border-r border-[var(--border)] bg-[#0a1018] py-2 transition-[width]',
        collapsed ? 'w-12' : 'w-44',
      )}
    >
      <button
        type="button"
        className="mx-1 mb-2 flex items-center justify-end rounded px-2 py-1 text-[var(--muted)] hover:bg-[var(--bg-elevated)]"
        onClick={() => setCollapsed(!collapsed)}
        aria-label={collapsed ? 'Expand navigation' : 'Collapse navigation'}
      >
        {collapsed ? <ChevronRight className="h-3.5 w-3.5" /> : <ChevronLeft className="h-3.5 w-3.5" />}
      </button>
      {items.map(({ id, label, icon: Icon }) => (
        <button
          key={id}
          type="button"
          title={label}
          onClick={() => setNav(id)}
          className={cn(
            'mx-1 flex items-center gap-2 rounded px-2 py-2 text-left text-[11px]',
            nav === id
              ? 'bg-[var(--bg-elevated)] text-[var(--text)]'
              : 'text-[var(--muted)] hover:bg-[var(--bg)]',
          )}
        >
          <Icon className="h-3.5 w-3.5 shrink-0" />
          {!collapsed && <span className="truncate">{label}</span>}
        </button>
      ))}
    </aside>
  )
}
