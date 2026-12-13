import type { PhysicalAnimState } from './types'

/** Maps physical state to eye/pose CSS modifiers for the Dash SVG. */
function poseClass(physical: PhysicalAnimState): string {
  switch (physical) {
    case 'reading_news':
      return 'pose-reading'
    case 'thinking':
      return 'pose-analyzing'
    case 'sleeping':
    case 'sitting':
      return 'pose-resting'
    case 'warning':
      return 'pose-warning'
    case 'inspecting_chart':
    case 'pointing':
      return 'pose-inspect'
    case 'greeting':
      return 'pose-greet'
    default:
      return 'pose-idle'
  }
}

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
  const pose = poseClass(physical)
  return (
    <div
      className={`dash-sprite ${cls} ${pose} ${reducedMotion ? 'dash-reduced' : ''}`}
      style={{
        width: 72 * sizeScale,
        height: 84 * sizeScale,
        animationDuration: reducedMotion ? undefined : `${Math.max(0.25, 1 / speed)}s`,
      }}
      aria-hidden
      data-pose={pose}
    >
      <img src="/pets/dash/dash.svg" alt="" draggable={false} />
    </div>
  )
}
