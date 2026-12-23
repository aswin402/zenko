import { useCallback, useEffect, useMemo, useState } from 'react'
import {
  ChevronDown,
  ChevronRight,
  Eye,
  FileText,
  Layers,
  Palette,
  SlidersHorizontal,
  Sparkles,
} from 'lucide-react'
import { api } from '@/lib/api'

interface TemplateFieldInfo {
  key: string
  kind: string
  required: boolean
  description: string
}

interface ZCraftTemplateInfo {
  id: string
  label: string
  category: string
  formats: string[]
  default_theme: string
  description: string
  keywords: string[]
  fields: TemplateFieldInfo[]
  sample_data: Record<string, unknown>
  match_score?: number
}

interface ZCraftThemeInfo {
  id: string
  label: string
  is_default_print: boolean
  is_default_deck: boolean
  page_bg_hex: string
  surface_hex: string
  ink_hex: string
  accent_hex: string
}

interface CustomTemplateEntry {
  name: string
  format: string
  hub_path: string
  bytes: number
}

interface TemplatesPayload {
  templates: ZCraftTemplateInfo[]
  themes: ZCraftThemeInfo[]
  custom_templates: CustomTemplateEntry[]
  custom_templates_dir: string
}

interface Props {
  onGenerated: (hubPath: string) => void
  onChanged: () => void
  toast: (msg: string, type?: 'success' | 'error' | 'info') => void
}

const FORMAT_FILTERS = ['all', 'pdf', 'docx', 'pptx'] as const
type FormatFilter = (typeof FORMAT_FILTERS)[number]

export function ZCraftTemplatesGallery({ onGenerated, onChanged, toast }: Props) {
  const [open, setOpen] = useState(false)
  const [loading, setLoading] = useState(false)
  const [payload, setPayload] = useState<TemplatesPayload | null>(null)
  const [formatFilter, setFormatFilter] = useState<FormatFilter>('all')
  const [searchQuery, setSearchQuery] = useState('')
  const [selectedTheme, setSelectedTheme] = useState<string>('') // empty = Zenko canonical default
  const [busyKey, setBusyKey] = useState<string | null>(null)
  const [editingId, setEditingId] = useState<string | null>(null)
  const [draftJson, setDraftJson] = useState<string>('')

  const fetchCatalog = useCallback(async (fmt: FormatFilter, q: string) => {
    setLoading(true)
    try {
      const qs = new URLSearchParams()
      if (fmt !== 'all') qs.set('format', fmt)
      if (q.trim()) qs.set('query', q.trim())
      const url = qs.toString() ? `/api/zcraft/templates?${qs}` : '/api/zcraft/templates'
      const res = await api<TemplatesPayload>(url)
      setPayload(res)
    } catch (err: any) {
      toast(err?.message || 'Failed to load ZCraft templates', 'error')
    } finally {
      setLoading(false)
    }
  }, [toast])

  useEffect(() => {
    if (!open) return
    const timer = window.setTimeout(() => {
      fetchCatalog(formatFilter, searchQuery)
    }, 120)
    return () => window.clearTimeout(timer)
  }, [open, formatFilter, searchQuery, fetchCatalog])

  const templates = useMemo(() => payload?.templates ?? [], [payload])
  const themes = useMemo(() => payload?.themes ?? [], [payload])
  const customTemplates = useMemo(() => payload?.custom_templates ?? [], [payload])

  const handleGenerate = async (tpl: ZCraftTemplateInfo, fmt: string) => {
    const key = `${tpl.id}:${fmt}`
    let parsedData: Record<string, unknown> | undefined
    if (editingId === tpl.id && draftJson.trim()) {
      try {
        parsedData = JSON.parse(draftJson)
      } catch {
        toast('Custom template JSON is invalid — fix syntax before generating.', 'error')
        return
      }
    }
    setBusyKey(key)
    try {
      const res = await api<{ ok: boolean; hub_path: string; bytes: number }>('/api/zcraft/from-template', {
        method: 'POST',
        body: JSON.stringify({
          template_id: tpl.id,
          format: fmt,
          theme: selectedTheme || undefined,
          data: parsedData,
        }),
      })
      toast(`Created ${tpl.label} (${fmt.toUpperCase()})`, 'success')
      onChanged()
      onGenerated(res.hub_path)
    } catch (err: any) {
      toast(err?.message || 'Template generation failed', 'error')
    } finally {
      setBusyKey(null)
    }
  }

  return (
    <div className="rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)]">
      <button
        type="button"
        onClick={() => setOpen((v) => !v)}
        className="flex w-full items-center justify-between gap-2 px-3 py-2 text-left transition-colors hover:bg-[var(--surface)]"
      >
        <div className="flex min-w-0 items-center gap-2">
          {open ? (
            <ChevronDown className="size-3.5 shrink-0 text-[var(--accent)]" />
          ) : (
            <ChevronRight className="size-3.5 shrink-0 text-[var(--accent)]" />
          )}
          <Layers className="size-3.5 shrink-0 text-[var(--accent)]" />
          <span className="text-[12.5px] font-medium text-[var(--fg)]">
            ZCraft Professional Templates
          </span>
          <span className="truncate font-mono text-[10.5px] text-[var(--muted)]">
            {payload
              ? `${payload.templates.length} presets · ${payload.custom_templates.length} custom`
              : 'PDF · DOCX · PPTX · 60/30/10 Zenko Theme'}
          </span>
        </div>
        <span className="shrink-0 font-mono text-[10.5px] text-[var(--muted)]">
          {open ? 'Hide' : 'Browse'}
        </span>
      </button>

      {open ? (
        <div className="flex flex-col gap-3 border-t border-[var(--border)] p-3">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="flex flex-wrap items-center gap-1">
              {FORMAT_FILTERS.map((fmt) => {
                const active = formatFilter === fmt
                return (
                  <button
                    key={fmt}
                    type="button"
                    onClick={() => setFormatFilter(fmt)}
                    className={`rounded border px-2 py-0.5 font-mono text-[10.5px] uppercase transition-colors ${
                      active
                        ? 'border-[var(--accent)] bg-[var(--accent)] text-[var(--primary-fg)]'
                        : 'border-[var(--border)] bg-[var(--surface)] text-[var(--fg)] hover:border-[var(--accent)]'
                    }`}
                  >
                    {fmt}
                  </button>
                )
              })}
            </div>

            <div className="flex flex-wrap items-center gap-2">
              <input
                type="text"
                value={searchQuery}
                onChange={(e) => setSearchQuery(e.target.value)}
                placeholder="Match intent (e.g. invoice, pitch, rfc)..."
                className="w-52 rounded border border-[var(--border)] bg-[var(--surface)] px-2 py-1 font-mono text-[11px] text-[var(--fg)] placeholder:text-[var(--muted)] focus:border-[var(--accent)] focus:outline-none"
              />
              <label className="inline-flex items-center gap-1.5 font-mono text-[10.5px] text-[var(--muted)]">
                <Palette className="size-3 text-[var(--accent)]" />
                <select
                  value={selectedTheme}
                  onChange={(e) => setSelectedTheme(e.target.value)}
                  className="rounded border border-[var(--border)] bg-[var(--surface)] px-2 py-1 font-mono text-[11px] text-[var(--fg)] focus:border-[var(--accent)] focus:outline-none"
                >
                  <option value="">Zenko Default (60/30/10)</option>
                  {themes.map((t) => (
                    <option key={t.id} value={t.id}>
                      {t.label}
                    </option>
                  ))}
                </select>
              </label>
            </div>
          </div>

          {loading && !payload ? (
            <p className="font-mono text-[11px] text-[var(--muted)]">Loading templates…</p>
          ) : (
            <div className="grid grid-cols-1 gap-2 md:grid-cols-2">
              {templates.map((tpl) => {
                const isEditing = editingId === tpl.id
                return (
                  <div
                    key={tpl.id}
                    className="flex flex-col justify-between gap-2 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--surface)] p-2.5"
                  >
                    <div className="flex flex-col gap-1">
                      <div className="flex items-start justify-between gap-2">
                        <div className="flex min-w-0 items-center gap-1.5">
                          <FileText className="size-3.5 shrink-0 text-[var(--accent)]" />
                          <span className="truncate text-[12px] font-medium text-[var(--fg)]">
                            {tpl.label}
                          </span>
                        </div>
                        <span className="shrink-0 rounded border border-[var(--border)] bg-[var(--bg)] px-1.5 py-0.5 font-mono text-[9.5px] uppercase text-[var(--muted)]">
                          {tpl.category}
                        </span>
                      </div>
                      <p className="text-[11px] leading-snug text-[var(--muted)]">
                        {tpl.description}
                      </p>
                    </div>

                    {isEditing ? (
                      <div className="flex flex-col gap-1">
                        <textarea
                          rows={6}
                          value={draftJson}
                          onChange={(e) => setDraftJson(e.target.value)}
                          spellCheck={false}
                          className="w-full rounded border border-[var(--border)] bg-[var(--bg)] p-2 font-mono text-[10.5px] text-[var(--fg)] focus:border-[var(--accent)] focus:outline-none"
                        />
                      </div>
                    ) : null}

                    <div className="flex flex-wrap items-center justify-between gap-1.5 pt-1">
                      <button
                        type="button"
                        onClick={() => {
                          if (isEditing) {
                            setEditingId(null)
                          } else {
                            setEditingId(tpl.id)
                            setDraftJson(JSON.stringify(tpl.sample_data, null, 2))
                          }
                        }}
                        className="inline-flex items-center gap-1 rounded border border-[var(--border)] bg-[var(--bg)] px-2 py-0.5 font-mono text-[10px] text-[var(--muted)] hover:border-[var(--accent)] hover:text-[var(--fg)]"
                      >
                        <SlidersHorizontal className="size-2.5 text-[var(--accent)]" />
                        <span>{isEditing ? 'Hide Data' : 'Customize Data'}</span>
                      </button>

                      <div className="flex flex-wrap items-center gap-1">
                        {tpl.formats.map((fmt) => {
                          const k = `${tpl.id}:${fmt}`
                          const isBusy = busyKey === k
                          return (
                            <button
                              key={fmt}
                              type="button"
                              disabled={busyKey !== null}
                              onClick={() => handleGenerate(tpl, fmt)}
                              className="inline-flex items-center gap-1 rounded border border-[var(--accent)] bg-[var(--bg)] px-2 py-0.5 font-mono text-[10px] uppercase text-[var(--fg)] transition-colors hover:bg-[var(--accent)] hover:text-[var(--primary-fg)] disabled:opacity-50"
                            >
                              <Sparkles className="size-2.5" />
                              <span>{isBusy ? '…' : fmt}</span>
                            </button>
                          )
                        })}
                      </div>
                    </div>
                  </div>
                )
              })}
            </div>
          )}

          {customTemplates.length > 0 ? (
            <div className="flex flex-col gap-1 border-t border-[var(--border)] pt-2">
              <span className="font-mono text-[10.5px] text-[var(--muted)]">
                Custom Templates ({payload?.custom_templates_dir})
              </span>
              <div className="flex flex-wrap gap-1.5">
                {customTemplates.map((ct) => (
                  <button
                    key={ct.hub_path}
                    type="button"
                    onClick={() => onGenerated(ct.hub_path)}
                    className="inline-flex items-center gap-1 rounded border border-[var(--border)] bg-[var(--surface)] px-2 py-0.5 font-mono text-[10.5px] text-[var(--fg)] hover:border-[var(--accent)]"
                  >
                    <Eye className="size-3 text-[var(--accent)]" />
                    <span>{ct.name}</span>
                  </button>
                ))}
              </div>
            </div>
          ) : (
            <p className="font-mono text-[10.5px] text-[var(--muted)]">
              Tip: Drop corporate <code>.docx</code> or <code>.pptx</code> templates into{' '}
              <code>{payload?.custom_templates_dir || 'hub:zcraft/templates/'}</code> — Zenko discovers and reuses them automatically.
            </p>
          )}
        </div>
      ) : null}
    </div>
  )
}
