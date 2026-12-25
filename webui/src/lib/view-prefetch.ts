import type { ActiveView } from '@/lib/types'
import { loadSettingsSchemas, loadStudioSchemas } from '@/lib/local-cache'

const prefetchedViews = new Set<ActiveView>()

const VIEW_PREFETCHERS: Readonly<Partial<Record<ActiveView, () => void>>> = {
  appearance: () => {
    void import('@/components/views/AppearanceStudio')
    void loadStudioSchemas()
  },
  telemetry: () => {
    void import('@/components/views/DashboardView')
  },
  graph: () => {
    void import('@/components/views/KnowledgeGraphView')
  },
  setup: () => {
    void import('@/components/views/SetupView')
    void loadSettingsSchemas()
  },
  gateways: () => {
    void import('@/components/views/GatewaysView')
  },
  memory: () => {
    void import('@/components/views/MemoryView')
  },
  automation: () => {
    void import('@/components/views/AutomationView')
  },
}

/** Predictively warms a lazy view chunk & its static schema once (safe on hover/focus). */
export function prefetchView(view: ActiveView): void {
  if (prefetchedViews.has(view)) return
  const loader = VIEW_PREFETCHERS[view]
  if (!loader) return
  prefetchedViews.add(view)
  loader()
}

/** Schedules quiet background warming of the most visited secondary views during idle frames. */
export function scheduleIdlePrefetch(): () => void {
  if (typeof window === 'undefined') return () => {}
  const run = () => {
    void loadStudioSchemas()
    prefetchView('telemetry')
  }
  const ric = (window as any).requestIdleCallback as
    | ((cb: () => void, opts?: { timeout: number }) => number)
    | undefined
  if (typeof ric === 'function') {
    const id = ric(run, { timeout: 2500 })
    return () => {
      const cic = (window as any).cancelIdleCallback as ((id: number) => void) | undefined
      cic?.(id)
    }
  }
  const timer = window.setTimeout(run, 1800)
  return () => window.clearTimeout(timer)
}
