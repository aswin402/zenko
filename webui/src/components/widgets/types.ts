export type WidgetKind =
  | 'weather'
  | 'stocks'
  | 'focus_clock'
  | 'music_player'
  | 'system_pulse'
  | 'quick_notes'
  | 'generative'
  | 'custom'

export type WidgetRenderer = 'builtin' | 'declarative' | 'sandbox_html'

export type WidgetSize = 'compact' | 'standard' | 'expanded'

export interface WidgetSecretRequirement {
  key: string
  label: string
  description?: string
  docs_url?: string | null
}

export interface WidgetDataSource {
  type: 'builtin' | 'static' | 'http_json' | 'local_command'
  url?: string
  method?: string
  headers?: Record<string, string>
  body?: string | null
  json_path?: string | null
  program?: string
  args?: string[]
}

export interface WidgetManifest {
  id: string
  title: string
  subtitle: string
  icon: string
  kind: WidgetKind
  renderer: WidgetRenderer
  size: WidgetSize
  refresh_secs: number
  enabled: boolean
  pinned: boolean
  order: number
  config: Record<string, unknown>
  data_source: WidgetDataSource
  required_secrets: WidgetSecretRequirement[]
  declarative_spec?: Record<string, unknown> | null
  html_template?: string | null
  state: Record<string, unknown>
  cached_data?: Record<string, unknown> | null
  last_refreshed_at?: string | null
  last_error?: string | null
  created_by: 'catalog' | 'agent' | 'user'
  created_at: string
  updated_at: string
  missing_secrets?: WidgetSecretRequirement[]
  needs_setup?: boolean
}

export interface WidgetCatalogEntry {
  id: string
  title: string
  subtitle: string
  description: string
  category: string
  icon: string
  kind: WidgetKind
  size: WidgetSize
  refresh_secs: number
  requires_key: boolean
}

export interface WidgetsListResponse {
  widgets: WidgetManifest[]
  catalog: WidgetCatalogEntry[]
}
