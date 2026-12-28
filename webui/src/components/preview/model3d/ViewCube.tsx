/**
 * Interactive 2D SVG Orientation ViewCube Gizmo.
 * Projects the 6 canonical 3D axes using the live camera yaw/pitch angles, depth-sorts poles
 * back-to-front, strictly inherits Zenko's 60/30/10 theme tokens, and snaps camera views on click.
 */

import { useImperativeHandle, useState, forwardRef } from 'react'
import type { CameraViewPreset, Vec3 } from './types'

export interface ViewCubeHandle {
  syncOrientation: (yaw: number, pitch: number) => void
}

interface AxisPoleDescriptor {
  id: CameraViewPreset
  label: string
  dir: Vec3
  primary: boolean
  positive: boolean
}

const AXIS_POLES: readonly AxisPoleDescriptor[] = [
  { id: 'right', label: 'X', dir: [1, 0, 0], primary: false, positive: true },
  { id: 'left', label: '-X', dir: [-1, 0, 0], primary: false, positive: false },
  { id: 'top', label: 'Y', dir: [0, 1, 0], primary: true, positive: true },
  { id: 'bottom', label: '-Y', dir: [0, -1, 0], primary: false, positive: false },
  { id: 'front', label: 'Z', dir: [0, 0, 1], primary: false, positive: true },
  { id: 'back', label: '-Z', dir: [0, 0, -1], primary: false, positive: false },
]

const CENTER = 30
const ARM_LEN = 19

interface ViewCubeProps {
  onSelectView: (preset: CameraViewPreset) => void
}

export const ViewCube = forwardRef<ViewCubeHandle, ViewCubeProps>(function ViewCube(
  { onSelectView },
  ref,
) {
  const [angles, setAngles] = useState<{ yaw: number; pitch: number }>({ yaw: 0.62, pitch: 0.34 })

  useImperativeHandle(ref, () => ({
    syncOrientation(yaw: number, pitch: number) {
      setAngles((prev) =>
        Math.abs(prev.yaw - yaw) < 0.008 && Math.abs(prev.pitch - pitch) < 0.008
          ? prev
          : { yaw, pitch },
      )
    },
  }))

  // Project world unit vectors into camera space (right, up, depth)
  const cy = Math.cos(angles.yaw)
  const sy = Math.sin(angles.yaw)
  const cp = Math.cos(angles.pitch)
  const sp = Math.sin(angles.pitch)

  // Camera basis vectors matching renderer eye = [sin(yaw)*cos(pitch), sin(pitch), cos(yaw)*cos(pitch)]
  const rightX = cy, rightY = 0, rightZ = -sy
  const upX = -sy * sp, upY = cp, upZ = -cy * sp
  const fwdX = sy * cp, fwdY = sp, fwdZ = cy * cp

  const projected = AXIS_POLES.map((pole) => {
    const [dx, dy, dz] = pole.dir
    const sx = dx * rightX + dy * rightY + dz * rightZ
    const syScreen = dx * upX + dy * upY + dz * upZ
    const depth = dx * fwdX + dy * fwdY + dz * fwdZ
    return {
      pole,
      x: CENTER + sx * ARM_LEN,
      y: CENTER - syScreen * ARM_LEN,
      depth,
    }
  }).sort((a, b) => a.depth - b.depth)

  return (
    <div
      className="pointer-events-auto select-none rounded-full border border-[var(--border)] bg-[var(--surface)]/80 backdrop-blur-md shadow-sm transition-colors hover:border-[var(--accent)]/45"
      title="Click axis to snap camera view"
    >
      <svg width={60} height={60} viewBox="0 0 60 60" className="block overflow-visible">
        <circle
          cx={CENTER}
          cy={CENTER}
          r={24}
          fill="none"
          stroke="var(--border)"
          strokeWidth={0.75}
          strokeOpacity={0.5}
        />
        {projected.map(({ pole, x, y, depth }) => {
          const isFront = depth >= -0.05
          const radius = pole.positive ? (isFront ? 6.6 : 5.4) : 4.2
          const fill = pole.primary
            ? 'var(--accent)'
            : pole.positive
              ? 'var(--fg)'
              : 'var(--surface)'
          const textFill = pole.primary
            ? 'var(--primary-fg, #ffffff)'
            : pole.positive
              ? 'var(--bg)'
              : 'var(--muted)'
          const stroke = pole.primary ? 'var(--accent)' : 'var(--border)'
          const opacity = isFront ? 1 : 0.45

          return (
            <g
              key={pole.id}
              className="cursor-pointer"
              opacity={opacity}
              onClick={(e) => {
                e.stopPropagation()
                onSelectView(pole.id)
              }}
            >
              {pole.positive && (
                <line
                  x1={CENTER}
                  y1={CENTER}
                  x2={x}
                  y2={y}
                  stroke={pole.primary ? 'var(--accent)' : 'var(--muted)'}
                  strokeWidth={pole.primary ? 1.5 : 1.15}
                  strokeOpacity={0.85}
                />
              )}
              <circle cx={x} cy={y} r={radius} fill={fill} stroke={stroke} strokeWidth={1} />
              {pole.positive && (
                <text
                  x={x}
                  y={y + 0.5}
                  textAnchor="middle"
                  dominantBaseline="central"
                  fill={textFill}
                  fontSize="7.5"
                  fontWeight="700"
                  fontFamily="ui-monospace, SFMono-Regular, Menlo, monospace"
                >
                  {pole.label}
                </text>
              )}
            </g>
          )
        })}
      </svg>
    </div>
  )
})
