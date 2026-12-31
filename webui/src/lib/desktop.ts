/**
 * Native Tauri v2 desktop window & hardware WebView zoom bridge.
 * Gracefully degrades to zero-throw no-ops / CSS viewport zoom inside standard browsers.
 */

export const APP_ZOOM_MIN = 75
export const APP_ZOOM_MAX = 150
export const APP_ZOOM_STEP = 5
export const CHAT_ZOOM_MIN = 80
export const CHAT_ZOOM_MAX = 150
export const DESKTOP_ZOOM_PRESETS = [90, 100, 110, 120, 130] as const

const STORAGE_ZOOM_KEY = 'zenko_app_zoom_percent'

export type ResizeDirection =
  | 'North'
  | 'South'
  | 'East'
  | 'West'
  | 'NorthEast'
  | 'NorthWest'
  | 'SouthEast'
  | 'SouthWest'

interface TauriWindowHandle {
  minimize?: () => Promise<void>
  toggleMaximize?: () => Promise<void>
  isMaximized?: () => Promise<boolean>
  close?: () => Promise<void>
  startDragging?: () => Promise<void>
  startResizeDragging?: (direction: ResizeDirection) => Promise<void>
  onResized?: (cb: () => void) => Promise<() => void>
}

interface TauriWebviewHandle {
  setZoom?: (scaleFactor: number) => Promise<void>
}

interface TauriGlobal {
  core?: {
    invoke?: <T = unknown>(cmd: string, args?: Record<string, unknown>) => Promise<T>
  }
  window?: {
    getCurrentWindow?: () => TauriWindowHandle
  }
  webview?: {
    getCurrentWebview?: () => TauriWebviewHandle
  }
}

function getTauriGlobal(): TauriGlobal | null {
  if (typeof window === 'undefined') return null
  const g = (window as unknown as { __TAURI__?: TauriGlobal; __TAURI_INTERNALS__?: unknown }).__TAURI__
  return g ?? null
}

/** True exclusively when running inside the native Zenko Tauri v2 desktop shell. */
export function isZenkoDesktop(): boolean {
  if (typeof window === 'undefined') return false
  const win = window as unknown as { __TAURI__?: TauriGlobal; __TAURI_INTERNALS__?: unknown }
  return Boolean(win.__TAURI__?.window?.getCurrentWindow || win.__TAURI_INTERNALS__)
}

export function clampAppZoom(raw?: number | null): number {
  const n = Number(raw)
  if (!Number.isFinite(n)) return 100
  return Math.min(APP_ZOOM_MAX, Math.max(APP_ZOOM_MIN, Math.round(n)))
}

export function clampChatZoom(raw?: number | null): number {
  const n = Number(raw)
  if (!Number.isFinite(n)) return 100
  return Math.min(CHAT_ZOOM_MAX, Math.max(CHAT_ZOOM_MIN, Math.round(n)))
}

function currentWindow(): TauriWindowHandle | null {
  try {
    return getTauriGlobal()?.window?.getCurrentWindow?.() ?? null
  } catch {
    return null
  }
}

function currentWebview(): TauriWebviewHandle | null {
  try {
    return getTauriGlobal()?.webview?.getCurrentWebview?.() ?? null
  } catch {
    return null
  }
}

let lastAppliedZoom = -1

function syncRootCssZoom(root: HTMLElement, factor: number | null): void {
  if (factor == null || Math.abs(factor - 1) < 1e-4) {
    root.style.zoom = ''
    root.style.removeProperty('--zenko-css-zoom')
  } else {
    root.style.zoom = `${Math.round(factor * 100)}%`
    root.style.setProperty('--zenko-css-zoom', String(factor))
  }
}

/**
 * Returns the active CSS root zoom factor applied on `<html>` (1 when native Tauri
 * WebView zoom or 100% scale is active) so portaled overlays can stay viewport-aligned.
 */
export function getRootCssZoom(): number {
  if (typeof document === 'undefined') return 1
  const raw = document.documentElement.style.getPropertyValue('--zenko-css-zoom')
  const parsed = Number(raw)
  return Number.isFinite(parsed) && parsed > 0 ? parsed : 1
}

/**
 * Applies Total App Zoom natively via Tauri WebView `setZoom(factor)` inside `zenko-desktop`
 * (zero blur, identical to browser zoom) or cleanly via CSS root zoom inside regular browsers.
 */
export function applyAppZoom(percent?: number | null): number {
  const clamped = clampAppZoom(percent)
  if (typeof window === 'undefined') return clamped

  try {
    window.localStorage.setItem(STORAGE_ZOOM_KEY, String(clamped))
  } catch {
    // ignore private storage restrictions
  }

  if (clamped === lastAppliedZoom) return clamped
  lastAppliedZoom = clamped

  const factor = clamped / 100
  const desktop = isZenkoDesktop()
  const root = document.documentElement

  if (desktop) {
    // Clear CSS zoom so native WebKitGTK hardware zoom handles scaling without double-zooming
    syncRootCssZoom(root, null)
    const wv = currentWebview()
    if (wv?.setZoom) {
      wv.setZoom(factor).catch(() => {
        syncRootCssZoom(root, factor)
      })
    } else {
      const invoke = getTauriGlobal()?.core?.invoke
      if (invoke) {
        invoke('plugin:webview|set_webview_zoom', { value: factor }).catch(() => {
          syncRootCssZoom(root, factor)
        })
      } else {
        syncRootCssZoom(root, factor)
      }
    }
  } else {
    syncRootCssZoom(root, factor)
  }

  root.dataset.appZoom = String(clamped)
  return clamped
}

/** Syncs `data-zenko-maximized` on `<html>` so rounded outer corners flush cleanly when maximized. */
export function syncDesktopMaximizedAttr(maximized: boolean): void {
  if (typeof document === 'undefined') return
  document.documentElement.dataset.zenkoMaximized = maximized ? 'true' : 'false'
}

/** Restores cached zoom and tags the desktop root attribute immediately on cold boot. */
export function applyCachedAppZoomOnBoot() {
  if (typeof window === 'undefined') return
  if (isZenkoDesktop()) {
    document.documentElement.dataset.zenkoDesktop = 'true'
    desktopIsMaximized()
      .then((max) => syncDesktopMaximizedAttr(Boolean(max)))
      .catch(() => {})
  }
  try {
    const raw = window.localStorage.getItem(STORAGE_ZOOM_KEY)
    if (!raw) return
    const parsed = Number(raw)
    if (Number.isFinite(parsed) && parsed !== 100) {
      applyAppZoom(parsed)
    }
  } catch {
    // ignore
  }
}

export async function desktopMinimize(): Promise<void> {
  try {
    await currentWindow()?.minimize?.()
  } catch {
    // no-op outside desktop
  }
}

export async function desktopToggleMaximize(): Promise<boolean> {
  try {
    const win = currentWindow()
    if (!win?.toggleMaximize) return false
    await win.toggleMaximize()
    const next = (await win.isMaximized?.()) ?? false
    syncDesktopMaximizedAttr(next)
    return next
  } catch {
    return false
  }
}

export async function desktopIsMaximized(): Promise<boolean> {
  try {
    return (await currentWindow()?.isMaximized?.()) ?? false
  } catch {
    return false
  }
}

export async function desktopClose(): Promise<void> {
  try {
    await currentWindow()?.close?.()
  } catch {
    // no-op outside desktop
  }
}

export async function desktopStartDragging(): Promise<void> {
  try {
    await currentWindow()?.startDragging?.()
  } catch {
    // no-op outside desktop
  }
}

export async function desktopStartResizeDragging(direction: ResizeDirection): Promise<void> {
  try {
    await currentWindow()?.startResizeDragging?.(direction)
  } catch {
    // no-op outside desktop
  }
}

export function subscribeDesktopResized(onState: (maximized: boolean) => void): () => void {
  const win = currentWindow()
  if (!win?.onResized) return () => {}
  let disposed = false
  let unlisten: (() => void) | null = null

  const refresh = () => {
    win
      .isMaximized?.()
      .then((max) => {
        if (!disposed) {
          const isMax = Boolean(max)
          syncDesktopMaximizedAttr(isMax)
          onState(isMax)
        }
      })
      .catch(() => {})
  }

  refresh()
  win
    .onResized(() => refresh())
    .then((fn) => {
      if (disposed) {
        fn()
      } else {
        unlisten = fn
      }
    })
    .catch(() => {})

  return () => {
    disposed = true
    unlisten?.()
  }
}
