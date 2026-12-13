import { useEffect } from 'react'
import { useMarketStore, type NavId } from '../store/marketStore'

const SHORTCUTS: Array<{ key: string; nav: NavId }> = [
  { key: '1', nav: 'terminal' },
  { key: '2', nav: 'options' },
  { key: '3', nav: 'ai' },
  { key: '4', nav: 'news' },
  { key: '5', nav: 'positions' },
  { key: '6', nav: 'timemachine' },
  { key: '7', nav: 'strategies' },
  { key: '8', nav: 'journal' },
  { key: '9', nav: 'settings' },
]

/** Alt+1..9 navigation; Alt+[ toggles sidebar. Ignored while typing in inputs. */
export function useKeyboardShortcuts() {
  const setNav = useMarketStore((s) => s.setNav)
  const sidebarCollapsed = useMarketStore((s) => s.sidebarCollapsed)
  const setSidebarCollapsed = useMarketStore((s) => s.setSidebarCollapsed)

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement | null
      if (
        target &&
        (target.tagName === 'INPUT' ||
          target.tagName === 'TEXTAREA' ||
          target.tagName === 'SELECT' ||
          target.isContentEditable)
      ) {
        return
      }
      if (!e.altKey || e.ctrlKey || e.metaKey) return
      if (e.key === '[' || e.code === 'BracketLeft') {
        e.preventDefault()
        setSidebarCollapsed(!sidebarCollapsed)
        return
      }
      const hit = SHORTCUTS.find((s) => s.key === e.key)
      if (hit) {
        e.preventDefault()
        setNav(hit.nav)
      }
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [setNav, setSidebarCollapsed, sidebarCollapsed])
}
