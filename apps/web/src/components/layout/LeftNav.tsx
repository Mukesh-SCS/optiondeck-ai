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
        'flex shrink-0 flex-col border-r border-[var(--border)] bg-[var(--bg-panel)] py-2 transition-[width]',
        collapsed ? 'w-12' : 'w-48',
      )}
    >
      <div
        className={cn(
          'mx-1 mb-2 flex items-center gap-2 rounded px-2 py-1.5',
          collapsed ? 'justify-center' : 'justify-between',
        )}
      >
        <div className="flex min-w-0 items-center gap-2">
          <img
            src="/favicon-32.png"
            alt="OptionDesk AI"
            width={24}
            height={24}
            className="h-6 w-6 shrink-0 rounded-sm"
          />
          {!collapsed && (
            <span className="truncate text-[13px] font-semibold tracking-tight text-[var(--text)]">
              OptionDesk AI
            </span>
          )}
        </div>
        <button
          type="button"
          className="rounded p-1 text-[var(--muted)] hover:bg-[var(--bg-elevated)]"
          onClick={() => setCollapsed(!collapsed)}
          aria-label={collapsed ? 'Expand navigation' : 'Collapse navigation'}
        >
          {collapsed ? (
            <ChevronRight className="h-3.5 w-3.5" />
          ) : (
            <ChevronLeft className="h-3.5 w-3.5" />
          )}
        </button>
      </div>
      {items.map(({ id, label, icon: Icon }) => (
        <button
          key={id}
          type="button"
          title={label}
          onClick={() => setNav(id)}
          className={cn(
            'mx-1 flex items-center gap-2 rounded px-2 py-2 text-left text-[13px]',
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
