import { api } from '@/lib/api'
import type {
  ApprovalRecord,
  ChatProject,
  ChatUiStylePreset,
  ClarificationRecord,
  CliAgentStatus,
  QueuedPrompt,
  Session,
  SessionEvent,
  SessionTask,
  SettingsGroupSchema,
  StudioCategory,
  StudioOption,
  StudioSubComponent,
  ThemePresetMeta,
  UiCustomization,
  WorkspaceCheckpoint,
} from '@/lib/types'

const BOOT_CACHE_KEY = 'zenko:boot:v1'
const BOOT_THEME_KEY = 'zenko:boot:theme'
const MAX_CACHED_SESSIONS = 20
const MAX_BOOT_SESSIONS = 60
const SESSION_PREFETCH_DEBOUNCE_MS = 85

export interface BootCacheSnapshot {
  ui: UiCustomization
  sessions: Session[]
  projects: ChatProject[]
  config?: any
  savedAt: number
}

export interface CachedSessionPayload {
  session: Session
  events: SessionEvent[]
  siblings: Record<string, string[]>
  pending_approvals: ApprovalRecord[]
  pending_clarifications?: ClarificationRecord[]
  queued_prompts?: QueuedPrompt[]
  tasks?: SessionTask[]
  checkpoints?: WorkspaceCheckpoint[]
  fetchedAt: number
}

export interface StudioSchemasPayload {
  presets: ThemePresetMeta[]
  chat_ui_presets: ChatUiStylePreset[]
  global_theme_schema: StudioSubComponent[]
  studio_schema: StudioCategory[]
}

export interface SettingsSchemasPayload {
  settings_schema: SettingsGroupSchema[]
  execution_policy_options: StudioOption[]
  browser_engine_options: StudioOption[]
  browser_launch_mode_options: StudioOption[]
  cli_agents: CliAgentStatus[]
}

export function saveBootThemeTokens(bg: string, fg: string, mode: string): void {
  if (typeof window === 'undefined') return
  try {
    window.localStorage.setItem(BOOT_THEME_KEY, JSON.stringify({ bg, fg, mode }))
  } catch {
    /* ignore quota/private storage errors */
  }
}

export function readBootCache(): BootCacheSnapshot | null {
  if (typeof window === 'undefined') return null
  try {
    const raw = window.localStorage.getItem(BOOT_CACHE_KEY)
    if (!raw) return null
    const parsed = JSON.parse(raw) as BootCacheSnapshot
    if (!parsed || typeof parsed !== 'object' || !parsed.ui) return null
    return {
      ui: parsed.ui,
      sessions: Array.isArray(parsed.sessions) ? parsed.sessions : [],
      projects: Array.isArray(parsed.projects) ? parsed.projects : [],
      config: parsed.config,
      savedAt: Number(parsed.savedAt) || 0,
    }
  } catch {
    return null
  }
}

export function writeBootCache(snapshot: {
  ui: UiCustomization
  sessions: Session[]
  projects: ChatProject[]
  config?: any
}): void {
  if (typeof window === 'undefined') return
  try {
    const compact: BootCacheSnapshot = {
      ui: snapshot.ui,
      sessions: snapshot.sessions.slice(0, MAX_BOOT_SESSIONS),
      projects: snapshot.projects,
      config: snapshot.config
        ? {
            provider: snapshot.config.provider,
            policy: snapshot.config.policy,
            context: snapshot.config.context,
            general: snapshot.config.general,
            notifications: snapshot.config.notifications,
          }
        : undefined,
      savedAt: Date.now(),
    }
    window.localStorage.setItem(BOOT_CACHE_KEY, JSON.stringify(compact))
  } catch {
    /* ignore quota errors cleanly */
  }
}

// ─── In-Memory Session LRU Cache + Hover Prefetch ────────────────────────────

const sessionLru = new Map<string, CachedSessionPayload>()
const inflightSessionFetches = new Map<string, Promise<CachedSessionPayload | null>>()
let hoverPrefetchTimer: number | null = null

export function getCachedSession(sid: string): CachedSessionPayload | null {
  const entry = sessionLru.get(sid)
  if (!entry) return null
  // Bump recency in O(1) via Map insertion order
  sessionLru.delete(sid)
  sessionLru.set(sid, entry)
  return entry
}

export function setCachedSession(sid: string, payload: Omit<CachedSessionPayload, 'fetchedAt'>): void {
  sessionLru.delete(sid)
  sessionLru.set(sid, { ...payload, fetchedAt: Date.now() })
  while (sessionLru.size > MAX_CACHED_SESSIONS) {
    const oldestKey = sessionLru.keys().next().value
    if (oldestKey !== undefined) {
      sessionLru.delete(oldestKey)
    } else {
      break
    }
  }
}

export function invalidateCachedSession(sid: string): void {
  sessionLru.delete(sid)
}

export function scheduleSessionPrefetch(sid: string): void {
  if (!sid || typeof window === 'undefined') return
  const cached = sessionLru.get(sid)
  if (cached && Date.now() - cached.fetchedAt < 15_000) return
  if (inflightSessionFetches.has(sid)) return

  if (hoverPrefetchTimer !== null) {
    window.clearTimeout(hoverPrefetchTimer)
  }
  hoverPrefetchTimer = window.setTimeout(() => {
    hoverPrefetchTimer = null
    if (inflightSessionFetches.has(sid)) return
    const req = api<Omit<CachedSessionPayload, 'fetchedAt'>>(
      `/api/sessions/${encodeURIComponent(sid)}`,
    )
      .then((data) => {
        setCachedSession(sid, data)
        return getCachedSession(sid)
      })
      .catch(() => null)
      .finally(() => {
        inflightSessionFetches.delete(sid)
      })
    inflightSessionFetches.set(sid, req)
  }, SESSION_PREFETCH_DEBOUNCE_MS)
}

export function cancelSessionPrefetch(): void {
  if (hoverPrefetchTimer !== null && typeof window !== 'undefined') {
    window.clearTimeout(hoverPrefetchTimer)
    hoverPrefetchTimer = null
  }
}

// ─── Lazy Static Schema Loaders (Deduplicated & HTTP ETag Cached) ────────────

let studioSchemasCache: StudioSchemasPayload | null = null
let studioSchemasInflight: Promise<StudioSchemasPayload | null> | null = null

export async function loadStudioSchemas(): Promise<StudioSchemasPayload | null> {
  if (studioSchemasCache) return studioSchemasCache
  if (studioSchemasInflight) return studioSchemasInflight
  studioSchemasInflight = api<StudioSchemasPayload>('/api/schemas/studio')
    .then((data) => {
      studioSchemasCache = data
      return data
    })
    .catch(() => null)
    .finally(() => {
      studioSchemasInflight = null
    })
  return studioSchemasInflight
}

let settingsSchemasCache: SettingsSchemasPayload | null = null
let settingsSchemasInflight: Promise<SettingsSchemasPayload | null> | null = null

export async function loadSettingsSchemas(force = false): Promise<SettingsSchemasPayload | null> {
  if (!force && settingsSchemasCache) return settingsSchemasCache
  if (!force && settingsSchemasInflight) return settingsSchemasInflight
  settingsSchemasInflight = api<SettingsSchemasPayload>('/api/schemas/settings')
    .then((data) => {
      settingsSchemasCache = data
      return data
    })
    .catch(() => null)
    .finally(() => {
      settingsSchemasInflight = null
    })
  return settingsSchemasInflight
}
