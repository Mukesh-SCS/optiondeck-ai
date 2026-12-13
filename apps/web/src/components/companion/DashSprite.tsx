import type { PhysicalAnimState } from './types'

export function DashSprite({
  physical,
  reducedMotion,
  sizeScale,
  speed,
}: {
  physical: PhysicalAnimState
  reducedMotion: boolean
  sizeScale: number
  speed: number
}) {
  const cls = reducedMotion ? 'dash-anim-sitting' : `dash-anim-${physical}`
  return (
    <div
      className={`dash-sprite ${cls}`}
      style={{
        width: 72 * sizeScale,
        height: 84 * sizeScale,
        animationDuration: reducedMotion ? undefined : `${Math.max(0.25, 1 / speed)}s`,
      }}
      aria-hidden
    >
      <img src="/pets/dash/dash.svg" alt="" draggable={false} />
    </div>
  )
}
