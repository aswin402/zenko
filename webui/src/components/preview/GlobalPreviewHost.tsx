import { Suspense, lazy, useEffect, useState, type ReactNode } from 'react'
import { AnimatePresence, motion } from 'motion/react'
import { useGlobalPreview } from '@/components/preview/GlobalPreviewContext'
import type { PreviewAnimationStyle } from '@/components/preview/types'
import { useSharedReducedMotion } from '@/lib/linear-spring'

const LazyGlobalPreviewSidebar = lazy(() =>
  import('@/components/preview/GlobalPreviewSidebar').then((m) => ({
    default: m.GlobalPreviewSidebar,
  })),
)

const PANEL_EASE: [number, number, number, number] = [0.22, 1, 0.36, 1]

const PANEL_DURATION_MS: Readonly<Record<PreviewAnimationStyle, number>> = {
  smooth_glide: 240,
  spring_snap: 270,
  crisp_fade: 160,
  instant: 0,
}

/**
 * Mounts the GPU-composited Global Right Preview Sidebar as a sibling of `<main>` at the App root.
 * Lazy-loads the heavy multi-format preview renderer only when a preview is first opened (0 KB on boot).
 */
export function GlobalPreviewHost({ hidden = false }: { hidden?: boolean }) {
  const { isOpen, previewConfig } = useGlobalPreview()
  const reducedMotion = useSharedReducedMotion()
  const active = isOpen && !hidden
  const durationMs = reducedMotion ? 0 : PANEL_DURATION_MS[previewConfig.animationStyle]
  const [rendered, setRendered] = useState(active)
  const [openPhase, setOpenPhase] = useState(active)

  useEffect(() => {
    if (active) {
      setRendered(true)
      if (durationMs === 0) {
        setOpenPhase(true)
        return
      }
      let raf2 = 0
      const raf1 = window.requestAnimationFrame(() => {
        raf2 = window.requestAnimationFrame(() => setOpenPhase(true))
      })
      return () => {
        window.cancelAnimationFrame(raf1)
        if (raf2) window.cancelAnimationFrame(raf2)
      }
    }
    setOpenPhase(false)
    if (!rendered) return
    if (durationMs === 0) {
      setRendered(false)
      return
    }
    const timer = window.setTimeout(() => setRendered(false), durationMs + 30)
    return () => window.clearTimeout(timer)
  }, [active, durationMs, rendered])

  if (!rendered) return null
  return (
    <Suspense fallback={null}>
      <LazyGlobalPreviewSidebar
        key="zenko-global-preview-sidebar"
        hidden={hidden}
        openPhase={openPhase}
        exiting={!active}
      />
    </Suspense>
  )
}

/** Smoothly glides `<FloatingDock>` away whenever the Right Widget Sidebar or Global Preview Sidebar is open. */
export function GlobalFloatingDockGuard({
  hidden,
  widgetsOpen = false,
  children,
}: {
  hidden: boolean
  widgetsOpen?: boolean
  children: ReactNode
}) {
  const { isOpen, previewConfig } = useGlobalPreview()
  const shouldHide = hidden || widgetsOpen || (isOpen && previewConfig.autoHideDock)
  return (
    <AnimatePresence initial={false}>
      {!shouldHide ? (
        <motion.div
          key="zenko-floating-dock-shell"
          initial={{ opacity: 0, x: 18 }}
          animate={{ opacity: 1, x: 0 }}
          exit={{ opacity: 0, x: 18 }}
          transition={{ duration: 0.23, ease: PANEL_EASE }}
          className="pointer-events-none fixed inset-0 z-30 [&>*]:pointer-events-auto"
        >
          {children}
        </motion.div>
      ) : null}
    </AnimatePresence>
  )
}
