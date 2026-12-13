import { useCallback, useEffect, useRef, useState } from 'react'
import './dash.css'
import { DashSprite } from './DashSprite'
import { PetAlertCenter } from './PetAlertCenter'
import { PetChatPanel } from './PetChatPanel'
import { PetSpeechBubble } from './PetSpeechBubble'
import { useCompanionEvents } from './useCompanionEvents'
import type { PhysicalAnimState } from './types'

function clamp(n: number, min: number, max: number) {
  return Math.min(max, Math.max(min, n))
}

function rand(min: number, max: number) {
  return min + Math.random() * (max - min)
}

export function DashPet() {
  const { snap, ackLocal, setSnap } = useCompanionEvents()
  const [chatOpen, setChatOpen] = useState(false)
  const [dragging, setDragging] = useState(false)
  const [pos, setPos] = useState({ x: 0.82, y: 0.78 })
  const [physical, setPhysical] = useState<PhysicalAnimState>('idle')
  const areaRef = useRef<HTMLDivElement>(null)
  const draggingRef = useRef(false)
  const chatOpenRef = useRef(false)
  const jumpBusyRef = useRef(false)
  const targetRef = useRef<{ x: number; y: number } | null>(null)
  const posRef = useRef(pos)

  useEffect(() => {
    posRef.current = pos
  }, [pos])

  useEffect(() => {
    draggingRef.current = dragging
  }, [dragging])

  useEffect(() => {
    chatOpenRef.current = chatOpen
  }, [chatOpen])

  const seededRef = useRef(false)
  // Sync starting position from server once.
  useEffect(() => {
    if (seededRef.current || !snap.enabled) return
    seededRef.current = true
    setPos({
      x: clamp(snap.resting_x, 0.04, 0.96),
      y: clamp(snap.resting_y, 0.08, 0.94),
    })
  }, [snap.enabled, snap.resting_x, snap.resting_y])

  const onPointerDown = useCallback((e: React.PointerEvent) => {
    if (e.button !== 0) return
    const el = e.currentTarget as HTMLElement
    el.setPointerCapture(e.pointerId)
    draggingRef.current = true
    targetRef.current = null
    setDragging(true)
    setPhysical('dragged')
  }, [])

  const onPointerMove = useCallback((e: React.PointerEvent) => {
    if (!draggingRef.current || !areaRef.current) return
    const rect = areaRef.current.getBoundingClientRect()
    const x = clamp((e.clientX - rect.left) / rect.width, 0.04, 0.96)
    const y = clamp((e.clientY - rect.top) / rect.height, 0.08, 0.94)
    setPos({ x, y })
    setPhysical('dragged')
  }, [])

  const onPointerUp = useCallback(() => {
    draggingRef.current = false
    setDragging(false)
    const sleeping =
      snap.market_intel === 'SLEEPING' || snap.market_intel === 'MARKET_CLOSED'
    setPhysical(sleeping ? 'sleeping' : 'idle')
  }, [snap.market_intel])

  // Autonomous roam + self-jump across the full workspace.
  useEffect(() => {
    if (!snap.enabled || snap.reduced_motion) return

    const pickTarget = () => {
      targetRef.current = { x: rand(0.08, 0.92), y: rand(0.12, 0.9) }
    }

    const doJump = () => {
      if (jumpBusyRef.current || draggingRef.current || chatOpenRef.current) return
      jumpBusyRef.current = true
      setPhysical('jumping')
      window.setTimeout(() => {
        jumpBusyRef.current = false
        if (!draggingRef.current) setPhysical('idle')
      }, 700)
    }

    // Jump on its own every ~4–9s
    let jumpTimer = window.setTimeout(function scheduleJump() {
      doJump()
      jumpTimer = window.setTimeout(scheduleJump, rand(4000, 9000))
    }, rand(2500, 5000))

    // Wander toward random points
    pickTarget()
    const roamTimer = window.setInterval(() => {
      if (draggingRef.current || chatOpenRef.current || jumpBusyRef.current) return
      if (
        snap.market_intel === 'SLEEPING' ||
        snap.market_intel === 'MARKET_CLOSED'
      ) {
        setPhysical('sleeping')
        return
      }

      if (!targetRef.current || Math.random() < 0.18) pickTarget()
      const target = targetRef.current
      if (!target) return

      const cur = posRef.current
      const dx = target.x - cur.x
      const dy = target.y - cur.y
      const dist = Math.hypot(dx, dy)
      if (dist < 0.02) {
        setPhysical(Math.random() < 0.35 ? 'looking_around' : 'idle')
        pickTarget()
        return
      }

      const speed = dist > 0.28 ? 0.018 : 0.011
      const nx = clamp(cur.x + (dx / dist) * speed, 0.04, 0.96)
      const ny = clamp(cur.y + (dy / dist) * speed, 0.08, 0.94)
      setPos({ x: nx, y: ny })
      if (dist > 0.28) {
        setPhysical('running')
      } else {
        setPhysical(dx < 0 ? 'walking_left' : 'walking_right')
      }
    }, 80)

    return () => {
      window.clearInterval(roamTimer)
      window.clearTimeout(jumpTimer)
    }
  }, [snap.enabled, snap.reduced_motion, snap.market_intel])

  // Keep server snap alerts/intel, but local locomotion owns physical + position.
  useEffect(() => {
    setSnap((prev) => ({
      ...prev,
      resting_x: pos.x,
      resting_y: pos.y,
      physical,
    }))
  }, [pos, physical, setSnap])

  if (!snap.enabled) return null

  const unread = snap.alerts.filter((a) => !a.acknowledged).length

  return (
    <div
      ref={areaRef}
      className="pointer-events-none absolute inset-0 z-[60] overflow-hidden"
      aria-hidden={false}
    >
      <PetAlertCenter alerts={snap.alerts} onAck={ackLocal} />
      <div
        className={`dash-pet-root ${dragging ? 'dragging' : ''} ${snap.reduced_motion ? 'dash-reduced' : ''}`}
        style={{
          left: `${pos.x * 100}%`,
          top: `${pos.y * 100}%`,
          transform: 'translate(-50%, -100%)',
          transition: dragging || physical === 'jumping' ? 'none' : 'left 80ms linear, top 80ms linear',
        }}
        onPointerDown={onPointerDown}
        onPointerMove={onPointerMove}
        onPointerUp={onPointerUp}
        onPointerCancel={onPointerUp}
        onDoubleClick={() => setChatOpen((v) => !v)}
        title={`${snap.pet_name} · ${snap.market_intel} · drag anywhere · double-click to chat`}
        role="button"
        tabIndex={0}
        onKeyDown={(e) => {
          if (e.key === 'Enter' || e.key === ' ') setChatOpen((v) => !v)
          if (e.key === 'j' || e.key === 'J') {
            if (!jumpBusyRef.current) {
              jumpBusyRef.current = true
              setPhysical('jumping')
              window.setTimeout(() => {
                jumpBusyRef.current = false
                setPhysical('idle')
              }, 700)
            }
          }
        }}
      >
        {chatOpen && <PetChatPanel onClose={() => setChatOpen(false)} />}
        <PetSpeechBubble text={snap.bubble} />
        {unread > 0 && <span className="dash-badge">{unread}</span>}
        <DashSprite
          physical={physical}
          reducedMotion={snap.reduced_motion}
          sizeScale={snap.size_scale}
          speed={1}
        />
        <div className="mt-0.5 text-center text-[10px] text-[var(--muted)]">{snap.pet_name}</div>
      </div>
    </div>
  )
}
