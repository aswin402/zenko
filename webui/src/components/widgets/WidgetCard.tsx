import { memo, useEffect, useMemo, useRef, useState, type FormEvent } from 'react'
import {
  Activity,
  Bell,
  Check,
  Cloud,
  CloudDrizzle,
  CloudFog,
  CloudLightning,
  CloudRain,
  CloudSnow,
  CloudSun,
  Code,
  Cpu,
  Droplets,
  ExternalLink,
  Globe,
  KeyRound,
  Loader2,
  Music,
  Pause,
  Pin,
  Play,
  Plus,
  RefreshCw,
  RotateCcw,
  Settings2,
  SkipBack,
  SkipForward,
  Sparkles,
  StickyNote,
  Sun,
  Terminal,
  Timer,
  Trash2,
  TrendingDown,
  TrendingUp,
  Wind,
  X,
  type LucideIcon,
} from 'lucide-react'
import type { UiCustomization } from '@/lib/types'
import { cn } from '@/lib/utils'
import { ZenkoTooltip } from '@/components/ui/Tooltip'
import type { WidgetKind, WidgetManifest } from './types'

const WIDGET_ICON_MAP: Readonly<Record<string, LucideIcon>> = {
  cloud_sun: CloudSun,
  sun: Sun,
  cloud: Cloud,
  cloud_fog: CloudFog,
  cloud_drizzle: CloudDrizzle,
  cloud_rain: CloudRain,
  cloud_snow: CloudSnow,
  cloud_lightning: CloudLightning,
  trending_up: TrendingUp,
  timer: Timer,
  music: Music,
  activity: Activity,
  sticky_note: StickyNote,
  sparkles: Sparkles,
  globe: Globe,
  terminal: Terminal,
  cpu: Cpu,
  bell: Bell,
  code: Code,
}

function resolveWidgetIcon(name: string): LucideIcon {
  return WIDGET_ICON_MAP[name] || Sparkles
}

/** Smooth theme-inheriting SVG sparkline with soft accent area fill. */
function MicroSparkline({
  values,
  height = 30,
  className,
}: {
  values: readonly number[]
  height?: number
  className?: string
}) {
  if (values.length < 2) return null
  const min = Math.min(...values)
  const max = Math.max(...values)
  const span = Math.max(max - min, 0.0001)
  const w = 180
  const padY = 3
  const pts = values.map((v, i) => {
    const x = (i / (values.length - 1)) * w
    const y = padY + (1 - (v - min) / span) * (height - padY * 2)
    return `${x.toFixed(1)},${y.toFixed(1)}`
  })
  const linePath = `M ${pts.join(' L ')}`
  const areaPath = `${linePath} L ${w},${height} L 0,${height} Z`

  return (
    <svg
      viewBox={`0 0 ${w} ${height}`}
      preserveAspectRatio="none"
      className={cn('w-full overflow-visible', className)}
      style={{ height }}
      aria-hidden="true"
    >
      <path d={areaPath} fill="color-mix(in srgb, var(--accent) 14%, transparent)" />
      <path
        d={linePath}
        fill="none"
        stroke="var(--accent)"
        strokeWidth="1.6"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  )
}

function WeatherWidgetBody({
  widget,
  onPatchConfig,
  onRefresh,
}: {
  widget: WidgetManifest
  onPatchConfig: (cfg: Record<string, unknown>) => Promise<void>
  onRefresh: () => Promise<void>
}) {
  const data = widget.cached_data || {}
  const [editingCity, setEditingCity] = useState(false)
  const [cityDraft, setCityDraft] = useState(String(widget.config?.city || 'San Francisco'))
  const WeatherIcon = resolveWidgetIcon(String(data.weather_icon || 'cloud_sun'))
  const hourly = Array.isArray(data.hourly)
    ? data.hourly.filter((n): n is number => typeof n === 'number')
    : []
  const temp = typeof data.temperature === 'number' ? Math.round(data.temperature) : null
  const feels = typeof data.feels_like === 'number' ? Math.round(data.feels_like) : null
  const humidity = typeof data.humidity === 'number' ? data.humidity : null
  const wind = typeof data.wind_kph === 'number' ? Math.round(data.wind_kph) : null
  const unit = String(data.unit_symbol || '°C')

  const saveCity = async (e: FormEvent) => {
    e.preventDefault()
    const clean = cityDraft.trim()
    if (!clean) return
    setEditingCity(false)
    await onPatchConfig({ city: clean })
    await onRefresh()
  }

  return (
    <div className="flex flex-col gap-2.5">
      <div className="flex items-center justify-between gap-2">
        <div className="min-w-0">
          {editingCity ? (
            <form onSubmit={saveCity} className="flex items-center gap-1">
              <input
                type="text"
                value={cityDraft}
                onChange={(e) => setCityDraft(e.target.value)}
                autoFocus
                placeholder="City name..."
                className="h-6 w-32 rounded-md border border-[var(--accent)]/60 bg-[var(--bg)] px-2 text-[11px] text-[var(--fg)] outline-none"
              />
              <button
                type="submit"
                className="flex h-6 w-6 cursor-pointer items-center justify-center rounded-md bg-[var(--accent)] text-[var(--primary-fg)]"
              >
                <Check size={11} />
              </button>
            </form>
          ) : (
            <button
              type="button"
              onClick={() => {
                setCityDraft(String(widget.config?.city || 'San Francisco'))
                setEditingCity(true)
              }}
              title="Click to change city"
              className="cursor-pointer truncate text-left font-mono text-[10.5px] text-[var(--muted)] transition-colors hover:text-[var(--fg)]"
            >
              {String(data.location || widget.config?.city || 'San Francisco')}
            </button>
          )}
          <div className="mt-0.5 flex items-baseline gap-1.5">
            <span className="font-mono text-[26px] font-semibold leading-none tracking-tight text-[var(--fg)] tabular-nums">
              {temp !== null ? `${temp}${unit}` : '--'}
            </span>
            <span className="truncate text-[11px] text-[var(--muted)]">
              {String(data.condition || 'Syncing…')}
            </span>
          </div>
        </div>
        <div className="flex h-10 w-10 shrink-0 items-center justify-center rounded-xl border border-[var(--border)] bg-[var(--bg)]/80 text-[var(--accent)]">
          <WeatherIcon size={20} className="animate-[z-breathe_4.2s_ease-in-out_infinite]" />
        </div>
      </div>

      {hourly.length >= 2 ? <MicroSparkline values={hourly} height={26} /> : null}

      <div className="grid grid-cols-3 gap-1.5 font-mono text-[10px] text-[var(--muted)]">
        <div className="flex items-center gap-1 rounded-lg bg-[var(--bg)]/65 px-2 py-1">
          <span className="opacity-70">Feels</span>
          <span className="ml-auto text-[var(--fg)] tabular-nums">
            {feels !== null ? `${feels}°` : '—'}
          </span>
        </div>
        <div className="flex items-center gap-1 rounded-lg bg-[var(--bg)]/65 px-2 py-1">
          <Droplets size={10} className="shrink-0 text-[var(--accent)]" />
          <span className="ml-auto text-[var(--fg)] tabular-nums">
            {humidity !== null ? `${humidity}%` : '—'}
          </span>
        </div>
        <div className="flex items-center gap-1 rounded-lg bg-[var(--bg)]/65 px-2 py-1">
          <Wind size={10} className="shrink-0 text-[var(--muted)]" />
          <span className="ml-auto text-[var(--fg)] tabular-nums">
            {wind !== null ? `${wind}k` : '—'}
          </span>
        </div>
      </div>
    </div>
  )
}

function StocksWidgetBody({
  widget,
  onPatchConfig,
  onRefresh,
}: {
  widget: WidgetManifest
  onPatchConfig: (cfg: Record<string, unknown>) => Promise<void>
  onRefresh: () => Promise<void>
}) {
  const quotes = Array.isArray(widget.cached_data?.quotes)
    ? (widget.cached_data?.quotes as Array<{
        symbol: string
        price: number
        change_pct: number
        sparkline?: number[]
      }>)
    : []
  const [editing, setEditing] = useState(false)
  const [draft, setDraft] = useState(
    Array.isArray(widget.config?.symbols)
      ? (widget.config.symbols as string[]).join(', ')
      : 'NVDA, AAPL, BTC-USD',
  )

  const saveSymbols = async (e: FormEvent) => {
    e.preventDefault()
    const syms = draft
      .split(',')
      .map((s) => s.trim().toUpperCase())
      .filter(Boolean)
      .slice(0, 6)
    if (syms.length === 0) return
    setEditing(false)
    await onPatchConfig({ symbols: syms })
    await onRefresh()
  }

  return (
    <div className="flex flex-col gap-2">
      {editing ? (
        <form onSubmit={saveSymbols} className="flex items-center gap-1">
          <input
            type="text"
            value={draft}
            onChange={(e) => setDraft(e.target.value)}
            autoFocus
            placeholder="NVDA, AAPL, BTC-USD"
            className="h-7 min-w-0 flex-1 rounded-md border border-[var(--accent)]/60 bg-[var(--bg)] px-2 font-mono text-[10.5px] text-[var(--fg)] outline-none"
          />
          <button
            type="submit"
            className="flex h-7 w-7 cursor-pointer items-center justify-center rounded-md bg-[var(--accent)] text-[var(--primary-fg)]"
          >
            <Check size={12} />
          </button>
        </form>
      ) : null}

      {quotes.length === 0 ? (
        <div className="rounded-lg bg-[var(--bg)]/60 px-2.5 py-2 font-mono text-[11px] text-[var(--muted)]">
          Tap refresh to load live quotes…
        </div>
      ) : (
        <div className="flex flex-col gap-1.5">
          {quotes.map((q) => {
            const up = q.change_pct >= 0
            return (
              <div
                key={q.symbol}
                className="flex items-center gap-2 rounded-xl border border-[var(--border)]/65 bg-[var(--bg)]/65 px-2.5 py-1.5"
              >
                <div className="min-w-0 flex-1">
                  <div className="flex items-center gap-1.5">
                    <span className="font-mono text-[11.5px] font-semibold text-[var(--fg)]">
                      {q.symbol}
                    </span>
                    <span
                      className={cn(
                        'inline-flex items-center gap-0.5 rounded-full px-1.5 py-px font-mono text-[9.5px] tabular-nums',
                        up
                          ? 'bg-[color-mix(in_srgb,var(--accent)_16%,transparent)] text-[var(--accent)]'
                          : 'bg-[var(--card)] text-[var(--muted)]',
                      )}
                    >
                      {up ? <TrendingUp size={9} /> : <TrendingDown size={9} />}
                      {up ? '+' : ''}
                      {q.change_pct.toFixed(2)}%
                    </span>
                  </div>
                  <div className="font-mono text-[11px] text-[var(--muted)] tabular-nums">
                    ${q.price >= 1000 ? q.price.toLocaleString(undefined, { maximumFractionDigits: 0 }) : q.price.toFixed(2)}
                  </div>
                </div>
                {q.sparkline && q.sparkline.length >= 2 ? (
                  <div className="w-16 shrink-0">
                    <MicroSparkline values={q.sparkline} height={22} />
                  </div>
                ) : null}
              </div>
            )
          })}
        </div>
      )}

      {!editing ? (
        <button
          type="button"
          onClick={() => setEditing(true)}
          className="self-end cursor-pointer font-mono text-[10px] text-[var(--muted)] transition-colors hover:text-[var(--accent)]"
        >
          Edit symbols
        </button>
      ) : null}
    </div>
  )
}

function FocusClockWidgetBody({ widget }: { widget: WidgetManifest }) {
  const focusMin = Math.max(1, Number(widget.config?.focus_minutes ?? 25))
  const breakMin = Math.max(1, Number(widget.config?.break_minutes ?? 5))
  const [now, setNow] = useState(() => new Date())
  const [phase, setPhase] = useState<'focus' | 'break'>('focus')
  const [running, setRunning] = useState(false)
  const [remaining, setRemaining] = useState(focusMin * 60)
  const [completed, setCompleted] = useState(0)

  useEffect(() => {
    const id = window.setInterval(() => setNow(new Date()), 1000)
    return () => window.clearInterval(id)
  }, [])

  useEffect(() => {
    if (!running) return
    const id = window.setInterval(() => {
      setRemaining((prev) => {
        if (prev <= 1) {
          setRunning(false)
          if (phase === 'focus') {
            setCompleted((c) => c + 1)
            setPhase('break')
            return breakMin * 60
          }
          setPhase('focus')
          return focusMin * 60
        }
        return prev - 1
      })
    }, 1000)
    return () => window.clearInterval(id)
  }, [running, phase, focusMin, breakMin])

  const total = (phase === 'focus' ? focusMin : breakMin) * 60
  const progress = Math.max(0, Math.min(1, 1 - remaining / Math.max(1, total)))
  const radius = 21
  const circ = 2 * Math.PI * radius
  const mm = String(Math.floor(remaining / 60)).padStart(2, '0')
  const ss = String(remaining % 60).padStart(2, '0')
  const timeText = now.toLocaleTimeString([], {
    hour: '2-digit',
    minute: '2-digit',
    hour12: !widget.config?.hour_24,
  })
  const dateText = now.toLocaleDateString([], { weekday: 'short', month: 'short', day: 'numeric' })

  const switchPhase = (next: 'focus' | 'break') => {
    setRunning(false)
    setPhase(next)
    setRemaining((next === 'focus' ? focusMin : breakMin) * 60)
  }

  return (
    <div className="flex items-center justify-between gap-3">
      <div className="min-w-0 flex-1">
        <div className="font-mono text-[20px] font-semibold leading-tight tracking-tight text-[var(--fg)] tabular-nums">
          {timeText}
        </div>
        <div className="mt-0.5 font-mono text-[10px] text-[var(--muted)]">
          {dateText}
          {completed > 0 ? ` · ${completed} done` : ''}
        </div>
        <div className="mt-2 flex items-center gap-1">
          <button
            type="button"
            onClick={() => switchPhase('focus')}
            className={cn(
              'cursor-pointer rounded-md px-2 py-0.5 font-mono text-[10px] transition-colors',
              phase === 'focus'
                ? 'bg-[color-mix(in_srgb,var(--accent)_16%,var(--card))] text-[var(--accent)]'
                : 'text-[var(--muted)] hover:text-[var(--fg)]',
            )}
          >
            Focus
          </button>
          <button
            type="button"
            onClick={() => switchPhase('break')}
            className={cn(
              'cursor-pointer rounded-md px-2 py-0.5 font-mono text-[10px] transition-colors',
              phase === 'break'
                ? 'bg-[color-mix(in_srgb,var(--accent)_16%,var(--card))] text-[var(--accent)]'
                : 'text-[var(--muted)] hover:text-[var(--fg)]',
            )}
          >
            Break
          </button>
          <button
            type="button"
            aria-label={running ? 'Pause timer' : 'Start timer'}
            onClick={() => setRunning((r) => !r)}
            className="ml-auto flex h-6 w-6 cursor-pointer items-center justify-center rounded-lg border border-[var(--border)] bg-[var(--bg)] text-[var(--fg)] transition-colors hover:border-[var(--accent)]/60 hover:text-[var(--accent)]"
          >
            {running ? <Pause size={11} /> : <Play size={11} />}
          </button>
          <button
            type="button"
            aria-label="Reset timer"
            onClick={() => {
              setRunning(false)
              setRemaining((phase === 'focus' ? focusMin : breakMin) * 60)
            }}
            className="flex h-6 w-6 cursor-pointer items-center justify-center rounded-lg border border-[var(--border)] bg-[var(--bg)] text-[var(--muted)] transition-colors hover:text-[var(--fg)]"
          >
            <RotateCcw size={10.5} />
          </button>
        </div>
      </div>

      <div className="relative flex h-[52px] w-[52px] shrink-0 items-center justify-center">
        <svg viewBox="0 0 52 52" className="h-full w-full -rotate-90">
          <circle
            cx="26"
            cy="26"
            r={radius}
            fill="none"
            stroke="var(--border)"
            strokeWidth="3"
          />
          <circle
            cx="26"
            cy="26"
            r={radius}
            fill="none"
            stroke="var(--accent)"
            strokeWidth="3"
            strokeLinecap="round"
            strokeDasharray={circ}
            strokeDashoffset={circ * (1 - progress)}
            style={{ transition: 'stroke-dashoffset 320ms cubic-bezier(0.22, 1, 0.36, 1)' }}
          />
        </svg>
        <span className="absolute font-mono text-[10.5px] font-semibold text-[var(--fg)] tabular-nums">
          {mm}:{ss}
        </span>
      </div>
    </div>
  )
}

function MusicPlayerWidgetBody({
  widget,
  onAction,
}: {
  widget: WidgetManifest
  onAction: (action: string, payload?: Record<string, unknown>) => Promise<void>
}) {
  const data = widget.cached_data || {}
  const playing = Boolean(data.playing)
  const title = String(data.title || 'No active media')
  const artist = String(data.artist || 'Open Spotify, browser, or player')
  const player = String(data.player || '')

  return (
    <div className="flex flex-col gap-2.5">
      <div className="flex items-center gap-2.5">
        <div className="flex h-9 w-9 shrink-0 items-end justify-center gap-[2.5px] rounded-xl border border-[var(--border)] bg-[var(--bg)]/80 pb-2">
          {[0.45, 0.9, 0.65, 0.8].map((h, idx) => (
            <span
              key={idx}
              style={{
                height: playing ? `${Math.round(h * 16)}px` : '5px',
                animationDelay: `${idx * 130}ms`,
              }}
              className={cn(
                'w-[2.5px] rounded-full bg-[var(--accent)] transition-[height] duration-200',
                playing && 'animate-[z-breathe_0.9s_ease-in-out_infinite]',
              )}
            />
          ))}
        </div>
        <div className="min-w-0 flex-1">
          <div className="truncate text-[12px] font-medium text-[var(--fg)]">{title}</div>
          <div className="truncate font-mono text-[10px] text-[var(--muted)]">
            {artist}
            {player ? ` · ${player}` : ''}
          </div>
        </div>
      </div>

      <div className="flex items-center justify-center gap-2">
        <button
          type="button"
          aria-label="Previous track"
          onClick={() => void onAction('previous')}
          className="flex h-7 w-7 cursor-pointer items-center justify-center rounded-lg border border-[var(--border)] bg-[var(--bg)]/75 text-[var(--muted)] transition-colors hover:text-[var(--fg)]"
        >
          <SkipBack size={12} />
        </button>
        <button
          type="button"
          aria-label={playing ? 'Pause' : 'Play'}
          onClick={() => void onAction('play_pause')}
          className="flex h-8 w-8 cursor-pointer items-center justify-center rounded-full bg-[var(--accent)] text-[var(--primary-fg)] transition-opacity hover:opacity-90"
        >
          {playing ? <Pause size={13} /> : <Play size={13} className="translate-x-[0.5px]" />}
        </button>
        <button
          type="button"
          aria-label="Next track"
          onClick={() => void onAction('next')}
          className="flex h-7 w-7 cursor-pointer items-center justify-center rounded-lg border border-[var(--border)] bg-[var(--bg)]/75 text-[var(--muted)] transition-colors hover:text-[var(--fg)]"
        >
          <SkipForward size={12} />
        </button>
      </div>
    </div>
  )
}

function SystemPulseWidgetBody({ widget }: { widget: WidgetManifest }) {
  const data = widget.cached_data || {}
  const cpuPct = Math.max(0, Math.min(100, Number(data.cpu_pct ?? 0)))
  const memPct = Math.max(0, Math.min(100, Number(data.mem_used_pct ?? 0)))
  const rssMb = Number(data.zenko_rss_mb ?? 0)
  const sessions = Number(data.sessions ?? 0)
  const runningJobs = Number(data.running_jobs ?? 0)

  return (
    <div className="flex flex-col gap-2">
      <div className="grid grid-cols-3 gap-1.5 font-mono text-[10px]">
        <div className="rounded-lg bg-[var(--bg)]/70 px-2 py-1.5">
          <div className="text-[9px] text-[var(--muted)]">ZENKO</div>
          <div className="font-semibold text-[var(--fg)] tabular-nums">
            {rssMb > 0 ? `${rssMb.toFixed(0)}MB` : 'Live'}
          </div>
        </div>
        <div className="rounded-lg bg-[var(--bg)]/70 px-2 py-1.5">
          <div className="text-[9px] text-[var(--muted)]">CHATS</div>
          <div className="font-semibold text-[var(--fg)] tabular-nums">{sessions}</div>
        </div>
        <div className="rounded-lg bg-[var(--bg)]/70 px-2 py-1.5">
          <div className="text-[9px] text-[var(--muted)]">TASKS</div>
          <div
            className={cn(
              'font-semibold tabular-nums',
              runningJobs > 0 ? 'text-[var(--accent)]' : 'text-[var(--fg)]',
            )}
          >
            {runningJobs}
          </div>
        </div>
      </div>

      <div className="space-y-1.5 font-mono text-[10px]">
        <div>
          <div className="mb-0.5 flex justify-between text-[var(--muted)]">
            <span>CPU Load</span>
            <span className="text-[var(--fg)] tabular-nums">{cpuPct}%</span>
          </div>
          <div className="h-1.5 w-full overflow-hidden rounded-full bg-[var(--bg)]">
            <div
              className="h-full rounded-full bg-[var(--accent)] transition-[transform] duration-300"
              style={{ width: '100%', transformOrigin: 'left', transform: `scaleX(${cpuPct / 100})` }}
            />
          </div>
        </div>
        <div>
          <div className="mb-0.5 flex justify-between text-[var(--muted)]">
            <span>Memory</span>
            <span className="text-[var(--fg)] tabular-nums">{memPct}%</span>
          </div>
          <div className="h-1.5 w-full overflow-hidden rounded-full bg-[var(--bg)]">
            <div
              className="h-full rounded-full bg-[var(--fg)]/70 transition-[transform] duration-300"
              style={{ width: '100%', transformOrigin: 'left', transform: `scaleX(${memPct / 100})` }}
            />
          </div>
        </div>
      </div>
    </div>
  )
}

function QuickNotesWidgetBody({
  widget,
  onSaveState,
}: {
  widget: WidgetManifest
  onSaveState: (state: Record<string, unknown>) => Promise<void>
}) {
  const [text, setText] = useState(String(widget.state?.text || ''))
  const timerRef = useRef<number | null>(null)

  useEffect(() => {
    setText(String(widget.state?.text || ''))
  }, [widget.state?.text])

  const handleChange = (next: string) => {
    setText(next)
    if (timerRef.current !== null) window.clearTimeout(timerRef.current)
    timerRef.current = window.setTimeout(() => {
      void onSaveState({ text: next })
    }, 450)
  }

  return (
    <textarea
      value={text}
      onChange={(e) => handleChange(e.target.value)}
      rows={3}
      placeholder={String(widget.config?.placeholder || 'Quick scratchpad…')}
      className="zenko-thin-scroll w-full resize-none rounded-xl border border-[var(--border)]/70 bg-[var(--bg)]/70 px-2.5 py-2 text-[11.5px] leading-relaxed text-[var(--fg)] placeholder:text-[var(--muted)]/60 outline-none transition-colors focus:border-[var(--accent)]/60"
    />
  )
}

function DeclarativeWidgetBody({ widget }: { widget: WidgetManifest }) {
  const spec = (widget.declarative_spec || widget.cached_data || {}) as Record<string, unknown>
  const headline = typeof spec.headline === 'string' ? spec.headline : null
  const badge = typeof spec.badge === 'string' ? spec.badge : null
  const note = typeof spec.note === 'string' ? spec.note : null
  const metrics = Array.isArray(spec.metrics)
    ? (spec.metrics as Array<{ label: string; value: string; delta?: string }>)
    : []
  const sparkline = Array.isArray(spec.sparkline)
    ? spec.sparkline.filter((v): v is number => typeof v === 'number')
    : []
  const bars = Array.isArray(spec.bars)
    ? (spec.bars as Array<{ label: string; pct: number }>)
    : []
  const rows = Array.isArray(spec.rows)
    ? (spec.rows as Array<{ title: string; meta?: string }>)
    : []

  const hasStructured =
    Boolean(headline) || metrics.length > 0 || sparkline.length >= 2 || bars.length > 0 || rows.length > 0

  if (!hasStructured && widget.cached_data && Object.keys(widget.cached_data).length > 0) {
    const entries = Object.entries(widget.cached_data).slice(0, 5)
    return (
      <div className="flex flex-col gap-1 font-mono text-[10.5px]">
        {entries.map(([k, v]) => (
          <div
            key={k}
            className="flex items-center justify-between gap-2 rounded-lg bg-[var(--bg)]/65 px-2 py-1"
          >
            <span className="truncate text-[var(--muted)]">{k}</span>
            <span className="truncate text-[var(--fg)]">
              {typeof v === 'object' ? JSON.stringify(v).slice(0, 36) : String(v)}
            </span>
          </div>
        ))}
      </div>
    )
  }

  return (
    <div className="flex flex-col gap-2">
      {headline || badge ? (
        <div className="flex items-center justify-between gap-2">
          {headline ? (
            <span className="font-mono text-[18px] font-semibold text-[var(--fg)] tabular-nums">
              {headline}
            </span>
          ) : null}
          {badge ? (
            <span className="rounded-full bg-[color-mix(in_srgb,var(--accent)_16%,transparent)] px-2 py-0.5 font-mono text-[10px] text-[var(--accent)]">
              {badge}
            </span>
          ) : null}
        </div>
      ) : null}

      {metrics.length > 0 ? (
        <div className="grid grid-cols-2 gap-1.5">
          {metrics.slice(0, 4).map((m, idx) => (
            <div key={idx} className="rounded-lg bg-[var(--bg)]/70 px-2 py-1.5">
              <div className="truncate font-mono text-[9.5px] text-[var(--muted)]">{m.label}</div>
              <div className="flex items-baseline gap-1 font-mono text-[12px] font-semibold text-[var(--fg)]">
                <span>{m.value}</span>
                {m.delta ? <span className="text-[9.5px] text-[var(--accent)]">{m.delta}</span> : null}
              </div>
            </div>
          ))}
        </div>
      ) : null}

      {sparkline.length >= 2 ? <MicroSparkline values={sparkline} height={28} /> : null}

      {bars.length > 0 ? (
        <div className="space-y-1.5 font-mono text-[10px]">
          {bars.slice(0, 4).map((b, idx) => {
            const pct = Math.max(0, Math.min(100, Number(b.pct || 0)))
            return (
              <div key={idx}>
                <div className="mb-0.5 flex justify-between text-[var(--muted)]">
                  <span className="truncate">{b.label}</span>
                  <span className="text-[var(--fg)] tabular-nums">{pct}%</span>
                </div>
                <div className="h-1.5 w-full overflow-hidden rounded-full bg-[var(--bg)]">
                  <div
                    className="h-full rounded-full bg-[var(--accent)]"
                    style={{ width: `${pct}%` }}
                  />
                </div>
              </div>
            )
          })}
        </div>
      ) : null}

      {rows.length > 0 ? (
        <div className="flex flex-col gap-1">
          {rows.slice(0, 5).map((r, idx) => (
            <div
              key={idx}
              className="flex items-center justify-between gap-2 rounded-lg bg-[var(--bg)]/60 px-2 py-1 text-[11px]"
            >
              <span className="truncate text-[var(--fg)]">{r.title}</span>
              {r.meta ? (
                <span className="shrink-0 font-mono text-[10px] text-[var(--muted)]">{r.meta}</span>
              ) : null}
            </div>
          ))}
        </div>
      ) : null}

      {note ? <div className="text-[10.5px] text-[var(--muted)]">{note}</div> : null}
    </div>
  )
}

function SandboxHtmlWidgetBody({
  widget,
  ui,
}: {
  widget: WidgetManifest
  ui: UiCustomization
}) {
  const heightPx = widget.size === 'compact' ? 120 : widget.size === 'expanded' ? 250 : 172

  const srcDoc = useMemo(() => {
    const c = ui.colors
    const dataJson = JSON.stringify(widget.cached_data ?? {}).replace(/</g, '\\u003c')
    const stateJson = JSON.stringify(widget.state ?? {}).replace(/</g, '\\u003c')
    const bodyHtml = widget.html_template || '<div>Empty widget</div>'
    return `<!doctype html>
<html>
<head>
<meta charset="utf-8" />
<style>
  :root {
    --bg: ${c.background};
    --surface: ${c.surface};
    --card: ${c.card};
    --border: ${c.border};
    --fg: ${c.foreground};
    --muted: ${c.muted};
    --accent: ${c.accent};
    --primary: ${c.primary};
    --primary-fg: ${c.primary_foreground};
    --radius: ${ui.surface.radius_px ?? 10}px;
  }
  * { box-sizing: border-box; }
  html, body {
    margin: 0; padding: 0; width: 100%; height: 100%;
    background: transparent; color: var(--fg);
    font-family: ui-sans-serif, system-ui, -apple-system, sans-serif;
    font-size: 12px; overflow: hidden;
  }
</style>
</head>
<body>
${bodyHtml}
<script>
  window.__ZENKO_WIDGET_DATA__ = ${dataJson};
  window.__ZENKO_WIDGET_STATE__ = ${stateJson};
  window.zenkoWidgetAction = function(action, payload) {
    parent.postMessage({ zenkoWidgetId: ${JSON.stringify(widget.id)}, action, payload: payload || {} }, '*');
  };
</script>
</body>
</html>`
  }, [widget.html_template, widget.cached_data, widget.state, widget.id, ui.colors, ui.surface.radius_px])

  return (
    <iframe
      title={widget.title}
      sandbox="allow-scripts"
      srcDoc={srcDoc}
      style={{ height: heightPx }}
      className="w-full rounded-xl border-0 bg-transparent"
    />
  )
}

export const WidgetCard = memo(function WidgetCard({
  widget,
  ui,
  refreshing,
  onRefresh,
  onPatch,
  onDelete,
  onAction,
  onSaveSecret,
}: {
  widget: WidgetManifest
  ui: UiCustomization
  refreshing: boolean
  onRefresh: () => Promise<void>
  onPatch: (patch: Record<string, unknown>) => Promise<void>
  onDelete: () => Promise<void>
  onAction: (action: string, payload?: Record<string, unknown>) => Promise<void>
  onSaveSecret: (key: string, value: string) => Promise<void>
}) {
  const Icon = resolveWidgetIcon(widget.icon)
  const [menuOpen, setMenuOpen] = useState(false)
  const [secretValues, setSecretValues] = useState<Record<string, string>>({})
  const [savingKey, setSavingKey] = useState<string | null>(null)
  const missing = widget.missing_secrets || []

  const renderBody = () => {
    if (missing.length > 0) {
      return (
        <div className="flex flex-col gap-2 rounded-xl border border-[var(--accent)]/40 bg-[color-mix(in_srgb,var(--accent)_7%,var(--bg))] p-2.5">
          <div className="flex items-center gap-1.5 font-mono text-[10px] font-medium uppercase tracking-wider text-[var(--accent)]">
            <KeyRound size={11} />
            <span>Encrypted Vault Setup Required</span>
          </div>
          {missing.map((req) => (
            <form
              key={req.key}
              onSubmit={async (e) => {
                e.preventDefault()
                const val = (secretValues[req.key] || '').trim()
                if (!val) return
                setSavingKey(req.key)
                try {
                  await onSaveSecret(req.key, val)
                  setSecretValues((prev) => ({ ...prev, [req.key]: '' }))
                } finally {
                  setSavingKey(null)
                }
              }}
              className="flex flex-col gap-1.5"
            >
              <div className="flex items-center justify-between gap-1 text-[11px]">
                <span className="font-medium text-[var(--fg)]">{req.label}</span>
                {req.docs_url ? (
                  <a
                    href={req.docs_url}
                    target="_blank"
                    rel="noreferrer"
                    className="inline-flex items-center gap-0.5 font-mono text-[9.5px] text-[var(--accent)] hover:underline"
                  >
                    <span>Get key</span>
                    <ExternalLink size={9} />
                  </a>
                ) : null}
              </div>
              {req.description ? (
                <div className="text-[10.5px] text-[var(--muted)]">{req.description}</div>
              ) : null}
              <div className="flex items-center gap-1">
                <input
                  type="password"
                  value={secretValues[req.key] || ''}
                  onChange={(e) =>
                    setSecretValues((prev) => ({ ...prev, [req.key]: e.target.value }))
                  }
                  placeholder={`Paste ${req.key}…`}
                  className="h-7 min-w-0 flex-1 rounded-lg border border-[var(--border)] bg-[var(--bg)] px-2 font-mono text-[10.5px] text-[var(--fg)] outline-none focus:border-[var(--accent)]"
                />
                <button
                  type="submit"
                  disabled={savingKey === req.key || !(secretValues[req.key] || '').trim()}
                  className="h-7 shrink-0 cursor-pointer rounded-lg bg-[var(--accent)] px-2.5 text-[10.5px] font-medium text-[var(--primary-fg)] disabled:opacity-45"
                >
                  {savingKey === req.key ? 'Saving…' : 'Save'}
                </button>
              </div>
            </form>
          ))}
        </div>
      )
    }

    if (widget.renderer === 'sandbox_html' && widget.html_template) {
      return <SandboxHtmlWidgetBody widget={widget} ui={ui} />
    }
    if (widget.renderer === 'declarative') {
      return <DeclarativeWidgetBody widget={widget} />
    }

    const builtinRenderers: Readonly<Record<WidgetKind, () => React.ReactNode>> = {
      weather: () => (
        <WeatherWidgetBody
          widget={widget}
          onPatchConfig={(cfg) => onPatch({ config: cfg })}
          onRefresh={onRefresh}
        />
      ),
      stocks: () => (
        <StocksWidgetBody
          widget={widget}
          onPatchConfig={(cfg) => onPatch({ config: cfg })}
          onRefresh={onRefresh}
        />
      ),
      focus_clock: () => <FocusClockWidgetBody widget={widget} />,
      music_player: () => <MusicPlayerWidgetBody widget={widget} onAction={onAction} />,
      system_pulse: () => <SystemPulseWidgetBody widget={widget} />,
      quick_notes: () => (
        <QuickNotesWidgetBody widget={widget} onSaveState={(st) => onPatch({ state: st })} />
      ),
      generative: () => <DeclarativeWidgetBody widget={widget} />,
      custom: () => <DeclarativeWidgetBody widget={widget} />,
    }

    return (builtinRenderers[widget.kind] || builtinRenderers.generative)()
  }

  return (
    <section
      data-slot="zenko-widget-card"
      data-widget-id={widget.id}
      className="group/wcard relative flex flex-col gap-2.5 rounded-[16px] border border-[var(--border)] bg-[var(--card)]/78 p-3 transition-[border-color,background-color] duration-150 hover:border-[var(--border-strong)]"
    >
      <div className="flex items-center justify-between gap-2">
        <div className="flex min-w-0 items-center gap-2">
          <span className="flex h-6 w-6 shrink-0 items-center justify-center rounded-lg bg-[var(--bg)]/80 text-[var(--accent)]">
            <Icon size={13} />
          </span>
          <div className="min-w-0">
            <div className="flex items-center gap-1.5">
              <span className="truncate text-[12px] font-semibold tracking-tight text-[var(--fg)]">
                {widget.title}
              </span>
              {widget.created_by === 'agent' ? (
                <span className="rounded bg-[color-mix(in_srgb,var(--accent)_14%,transparent)] px-1 py-px font-mono text-[8.5px] uppercase text-[var(--accent)]">
                  AI
                </span>
              ) : null}
            </div>
          </div>
        </div>

        <div className="flex shrink-0 items-center gap-0.5 opacity-75 transition-opacity group-hover/wcard:opacity-100">
          {widget.data_source?.type !== 'static' ? (
            <ZenkoTooltip label="Refresh widget" side="left">
              <button
                type="button"
                aria-label={`Refresh ${widget.title}`}
                disabled={refreshing}
                onClick={() => void onRefresh()}
                className="flex h-6 w-6 cursor-pointer items-center justify-center rounded-md text-[var(--muted)] transition-colors hover:bg-[var(--bg)] hover:text-[var(--fg)] disabled:opacity-45"
              >
                {refreshing ? (
                  <Loader2 size={11.5} className="animate-spin text-[var(--accent)]" />
                ) : (
                  <RefreshCw size={11.5} />
                )}
              </button>
            </ZenkoTooltip>
          ) : null}
          <ZenkoTooltip label={widget.pinned ? 'Unpin widget' : 'Pin to top'} side="left">
            <button
              type="button"
              aria-label={widget.pinned ? 'Unpin widget' : 'Pin widget'}
              onClick={() => void onPatch({ pinned: !widget.pinned })}
              className={cn(
                'flex h-6 w-6 cursor-pointer items-center justify-center rounded-md transition-colors hover:bg-[var(--bg)]',
                widget.pinned ? 'text-[var(--accent)]' : 'text-[var(--muted)] hover:text-[var(--fg)]',
              )}
            >
              <Pin size={11.5} />
            </button>
          </ZenkoTooltip>
          <ZenkoTooltip label="Widget options" side="left">
            <button
              type="button"
              aria-label="Widget options"
              onClick={() => setMenuOpen((v) => !v)}
              className="flex h-6 w-6 cursor-pointer items-center justify-center rounded-md text-[var(--muted)] transition-colors hover:bg-[var(--bg)] hover:text-[var(--fg)]"
            >
              {menuOpen ? <X size={11.5} /> : <Settings2 size={11.5} />}
            </button>
          </ZenkoTooltip>
        </div>
      </div>

      {menuOpen ? (
        <div className="flex items-center justify-between gap-2 rounded-xl border border-[var(--border)] bg-[var(--bg)]/85 px-2.5 py-1.5 text-[10.5px]">
          <div className="flex items-center gap-1">
            {(['compact', 'standard', 'expanded'] as const).map((sz) => (
              <button
                key={sz}
                type="button"
                onClick={() => void onPatch({ size: sz })}
                className={cn(
                  'cursor-pointer rounded-md px-1.5 py-0.5 font-mono text-[9.5px] uppercase transition-colors',
                  widget.size === sz
                    ? 'bg-[var(--accent)] text-[var(--primary-fg)]'
                    : 'text-[var(--muted)] hover:text-[var(--fg)]',
                )}
              >
                {sz === 'compact' ? 'S' : sz === 'standard' ? 'M' : 'L'}
              </button>
            ))}
          </div>
          <button
            type="button"
            onClick={() => void onDelete()}
            className="inline-flex cursor-pointer items-center gap-1 rounded-md px-1.5 py-0.5 font-mono text-[10px] text-[var(--muted)] transition-colors hover:bg-[var(--card)] hover:text-[var(--accent)]"
          >
            <Trash2 size={10.5} />
            <span>Remove</span>
          </button>
        </div>
      ) : null}

      {renderBody()}

      {widget.last_error && missing.length === 0 ? (
        <div className="truncate font-mono text-[9.5px] text-[var(--muted)]">
          {widget.last_error}
        </div>
      ) : null}
    </section>
  )
})

export function WidgetCatalogAddButton({ onClick }: { onClick: () => void }) {
  return (
    <button
      type="button"
      onClick={onClick}
      className="flex h-7 w-7 cursor-pointer items-center justify-center rounded-lg text-[var(--muted)] transition-colors hover:bg-[var(--card)] hover:text-[var(--fg)]"
      aria-label="Add widget"
    >
      <Plus size={14} />
    </button>
  )
}
