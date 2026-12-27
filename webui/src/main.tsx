import { Component, Suspense, lazy, StrictMode, type ErrorInfo, type ReactNode } from 'react'
import { createRoot } from 'react-dom/client'
import { configureMath } from '@/components/ui/chatcn/math'
import { TooltipProvider } from '@/components/ui/chatcn/tooltip'
import { applyCachedAppZoomOnBoot } from '@/lib/desktop'
import App from './App.tsx'
import './index.css'

const LazyFullscreenPreviewStage = lazy(() =>
  import('@/components/preview/FullscreenPreviewStage').then((m) => ({
    default: m.FullscreenPreviewStage,
  })),
)

const isFullscreenPreviewBoot =
  typeof window !== 'undefined' &&
  new URLSearchParams(window.location.search).get('zenko_preview') === 'fullscreen'

// KaTeX JS & woff2-only CSS lazy-load on first math formula (zero eager boot bloat).
configureMath({ stylesheet: false })
// Apply saved app zoom immediately on boot (native Tauri WebView zoom on desktop).
applyCachedAppZoomOnBoot()

interface RootBoundaryState {
  error: Error | null
}

class RootErrorBoundary extends Component<{ children: ReactNode }, RootBoundaryState> {
  state: RootBoundaryState = { error: null }

  static getDerivedStateFromError(error: Error): RootBoundaryState {
    return { error }
  }

  componentDidCatch(error: Error, info: ErrorInfo) {
    console.error('[zenko-webui] Uncaught render error:', error, info.componentStack)
  }

  render() {
    if (!this.state.error) return this.props.children
    return (
      <div className="flex min-h-screen w-full items-center justify-center bg-[var(--bg)] p-6 text-[var(--fg)]">
        <div className="flex w-full max-w-lg flex-col gap-3 rounded-[var(--radius)] border border-[var(--border)] bg-[var(--surface)] p-5">
          <div className="text-[15px] font-semibold">Zenko UI encountered a render error</div>
          <pre className="max-h-48 overflow-auto rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)] p-3 font-mono text-[12px] whitespace-pre-wrap text-[var(--muted)]">
            {this.state.error.message || String(this.state.error)}
          </pre>
          <div className="flex items-center gap-2 pt-1">
            <button
              type="button"
              onClick={() => window.location.reload()}
              className="cursor-pointer rounded-[var(--radius-sm)] bg-[var(--accent)] px-3.5 py-1.5 text-[13px] font-medium text-[var(--primary-fg)] hover:opacity-90"
            >
              Reload
            </button>
          </div>
        </div>
      </div>
    )
  }
}

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <RootErrorBoundary>
      <TooltipProvider>
        {isFullscreenPreviewBoot ? (
          <Suspense fallback={null}>
            <LazyFullscreenPreviewStage />
          </Suspense>
        ) : (
          <App />
        )}
      </TooltipProvider>
    </RootErrorBoundary>
  </StrictMode>,
)
