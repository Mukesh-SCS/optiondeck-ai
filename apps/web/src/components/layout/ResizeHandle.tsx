import { type MouseEvent as ReactMouseEvent } from 'react'
import { useMarketStore } from '../../store/marketStore'

export function RightResizeHandle() {
  const setRightWidth = useMarketStore((s) => s.setRightWidth)
  const rightWidth = useMarketStore((s) => s.rightWidth)

  const onResizeStart = (e: ReactMouseEvent) => {
    e.preventDefault()
    const startX = e.clientX
    const startW = rightWidth
    const onMove = (ev: MouseEvent) => {
      setRightWidth(startW + (startX - ev.clientX))
    }
    const onUp = () => {
      window.removeEventListener('mousemove', onMove)
      window.removeEventListener('mouseup', onUp)
    }
    window.addEventListener('mousemove', onMove)
    window.addEventListener('mouseup', onUp)
  }

  return (
    <div
      className="w-1 shrink-0 cursor-ew-resize bg-transparent hover:bg-[var(--accent)]"
      onMouseDown={onResizeStart}
      role="separator"
      aria-orientation="vertical"
    />
  )
}
