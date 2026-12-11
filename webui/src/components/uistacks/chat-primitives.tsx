import {
  useEffect,
  useId,
  useMemo,
  useRef,
  useState,
  useSyncExternalStore,
  type KeyboardEvent,
  type ReactNode,
} from 'react'
import { AnimatePresence, motion, useReducedMotion, useSpring, useTransform } from 'motion/react'
import {
  Brain,
  Check,
  ChevronDown,
  CircleAlert,
  Clock,
  Copy,
  ExternalLink,
  Globe,
  RefreshCw,
  Search,
  Shield,
  ShieldCheck,
  Sparkles,
  TriangleAlert,
  X,
} from 'lucide-react'
import { cn } from '@/lib/utils'
import { SiteFavicon } from '@/components/ui/SiteFavicon'

const noSubscribe = () => () => {}

export function useUiStacksReduce(): boolean {
  const prefers = useReducedMotion()
  const hydrated = useSyncExternalStore(
    noSubscribe,
    () => true,
    () => false,
  )
  return hydrated && Boolean(prefers)
}

export const UISTACKS_SPRING = { type: 'spring', stiffness: 420, damping: 34 } as const
export const UISTACKS_BOUNCY = { type: 'spring', stiffness: 580, damping: 24 } as const
export const UISTACKS_EASE = [0.22, 1, 0.36, 1] as const

const FOCUS_RING =
  'outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)]/60 focus-visible:ring-offset-1 focus-visible:ring-offset-[var(--bg)]'

function formatClock(secs: number): string {
  const safe = Math.max(0, Math.floor(secs))
  return `${Math.floor(safe / 60)}:${String(safe % 60).padStart(2, '0')}`
}

export function DrawnCheck({ reduce, size = 14 }: { reduce: boolean; size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 16 16" aria-hidden="true" className="shrink-0">
      <motion.path
        d="M4.2 8.3 6.8 10.8 11.8 5.6"
        fill="none"
        stroke="currentColor"
        strokeWidth="1.8"
        strokeLinecap="round"
        strokeLinejoin="round"
        initial={reduce ? false : { pathLength: 0 }}
        animate={{ pathLength: 1 }}
        transition={{ duration: reduce ? 0 : 0.34, ease: UISTACKS_EASE, delay: reduce ? 0 : 0.06 }}
      />
    </svg>
  )
}

function DrawnMark({ kind, reduce }: { kind: 'check' | 'cross'; reduce: boolean }) {
  const draw = {
    initial: { pathLength: reduce ? 1 : 0 },
    animate: { pathLength: 1 },
    transition: { duration: reduce ? 0 : 0.32, ease: 'easeOut' as const, delay: reduce ? 0 : 0.1 },
  }
  return (
    <svg
      width="15"
      height="15"
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth={2.4}
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
    >
      {kind === 'check' ? (
        <motion.path d="M5 12.5l4.5 4.5L19 7.5" {...draw} />
      ) : (
        <>
          <motion.path d="M6.5 6.5l11 11" {...draw} />
          <motion.path d="M17.5 6.5l-11 11" {...draw} />
        </>
      )}
    </svg>
  )
}

function RollingNumber({ value, reduce, suffix = '' }: { value: number; reduce: boolean; suffix?: string }) {
  const springVal = useSpring(value, { stiffness: 190, damping: 26 })
  const text = useTransform(springVal, (v) => `${Math.round(v).toLocaleString('en-US')}${suffix}`)
  useEffect(() => {
    if (reduce) springVal.jump(value)
    else springVal.set(value)
  }, [springVal, value, reduce])
  return <motion.span className="tabular-nums">{text}</motion.span>
}

// ─── 1. Citation Row (adapted from uistacks.dev/r/citation-row) ───────────────

export interface UiStacksCitationSource {
  id: string
  title: string
  domain: string
  href?: string
  icon?: ReactNode
}

function CitationFavicon({
  source,
  size,
  className,
}: {
  source: UiStacksCitationSource
  size: number
  className?: string
}) {
  if (source.icon) {
    return (
      <span
        aria-hidden="true"
        className={cn(
          'grid shrink-0 place-items-center overflow-hidden rounded-full text-[var(--fg)]',
          className,
        )}
        style={{ width: size, height: size }}
      >
        {source.icon}
      </span>
    )
  }
  return (
    <SiteFavicon
      url={source.href}
      domain={source.domain || source.title}
      size={size}
      className={className}
    />
  )
}

export function UiStacksCitationRow({
  sources,
  maxIcons = 4,
  previewCount = 4,
  label,
  defaultOpen = false,
  className,
}: {
  sources: readonly UiStacksCitationSource[]
  maxIcons?: number
  previewCount?: number
  label?: string
  defaultOpen?: boolean
  className?: string
}) {
  const reduce = useUiStacksReduce()
  const [open, setOpen] = useState(defaultOpen)
  const [all, setAll] = useState(false)
  const triggerRef = useRef<HTMLButtonElement>(null)
  const id = useId()

  if (sources.length === 0) return null

  const stacked = sources.slice(0, maxIcons)
  const listed = all ? sources : sources.slice(0, previewCount)
  const text = label ?? `${sources.length} ${sources.length === 1 ? 'source' : 'sources'}`

  const onListKey = (e: KeyboardEvent<HTMLDivElement>) => {
    if (e.key === 'Escape') {
      e.preventDefault()
      setOpen(false)
      triggerRef.current?.focus()
      return
    }
    if (!['ArrowDown', 'ArrowUp', 'Home', 'End'].includes(e.key)) return
    const items = Array.from(e.currentTarget.querySelectorAll<HTMLElement>('[data-source]'))
    if (items.length === 0) return
    const at = items.indexOf(document.activeElement as HTMLElement)
    const to =
      e.key === 'Home'
        ? 0
        : e.key === 'End'
          ? items.length - 1
          : e.key === 'ArrowDown'
            ? Math.min(items.length - 1, at + 1)
            : Math.max(0, at - 1)
    e.preventDefault()
    items[to]?.focus()
  }

  return (
    <div
      data-uistacks="citation-row"
      onKeyDown={(e) => {
        if (e.key !== 'Escape' || !open || e.defaultPrevented) return
        e.preventDefault()
        setOpen(false)
        triggerRef.current?.focus()
      }}
      className="flex w-full max-w-[420px] flex-col items-start"
    >
      <motion.button
        ref={triggerRef}
        type="button"
        aria-expanded={open}
        aria-controls={`${id}-list`}
        onClick={() => {
          setOpen((v) => {
            if (v) setAll(false)
            return !v
          })
        }}
        whileTap={reduce ? undefined : { scale: 0.97 }}
        className={cn(
          'group inline-flex h-8 cursor-pointer items-center gap-2 rounded-full border pl-1.5 pr-2.5 text-[12px] leading-5 transition-colors',
          FOCUS_RING,
          open
            ? 'border-[var(--accent)]/45 bg-[var(--card)] text-[var(--fg)]'
            : 'border-[var(--border)] bg-[var(--surface)] text-[var(--muted)] hover:border-[var(--border-strong)] hover:text-[var(--fg)]',
          className,
        )}
      >
        <span className="flex items-center pl-0.5">
          {stacked.map((s, i) => (
            <motion.span
              key={s.id}
              className="flex"
              style={{ marginLeft: i === 0 ? 0 : -5, zIndex: stacked.length - i }}
              initial={reduce ? false : { opacity: 0, x: -4 }}
              animate={{ opacity: 1, x: 0 }}
              transition={{ ...UISTACKS_SPRING, delay: reduce ? 0 : i * 0.035 }}
            >
              <CitationFavicon
                source={s}
                size={19}
                className="border border-[var(--border)] bg-[var(--bg)] shadow-[0_0_0_1.5px_var(--surface)]"
              />
            </motion.span>
          ))}
        </span>
        <span className="whitespace-nowrap font-medium">{text}</span>
        <motion.span
          className="flex text-[var(--muted)]"
          animate={{ rotate: open ? 180 : 0 }}
          transition={reduce ? { duration: 0 } : UISTACKS_SPRING}
        >
          <ChevronDown size={14} />
        </motion.span>
      </motion.button>

      <AnimatePresence initial={false}>
        {open && (
          <motion.div
            key="list"
            id={`${id}-list`}
            initial={{ opacity: 0, height: reduce ? 'auto' : 0 }}
            animate={{ opacity: 1, height: 'auto' }}
            exit={{ opacity: 0, height: reduce ? 'auto' : 0 }}
            transition={reduce ? { duration: 0.12 } : UISTACKS_SPRING}
            className="w-full overflow-hidden pt-2"
          >
            <div
              role="group"
              aria-label={`Sources, ${sources.length}`}
              onKeyDown={onListKey}
              className="w-full rounded-[16px] border border-[var(--border)] bg-[var(--surface)] p-1.5 shadow-[0_10px_28px_rgba(0,0,0,0.18)]"
            >
              <ul className="flex flex-col gap-0.5">
                {listed.map((s) => (
                  <li key={s.id}>
                    {s.href ? (
                      <a
                        data-source
                        href={s.href}
                        target="_blank"
                        rel="noreferrer"
                        className={cn(
                          'group/row flex items-center gap-2.5 rounded-[10px] px-2 py-1.5 transition-colors hover:bg-[var(--card)]',
                          FOCUS_RING,
                        )}
                      >
                        <span className="grid size-7 shrink-0 place-items-center rounded-[8px] border border-[var(--border)] bg-[var(--bg)]">
                          <CitationFavicon source={s} size={18} />
                        </span>
                        <span className="min-w-0 flex-1">
                          <span className="block truncate text-[12.5px] font-medium leading-snug text-[var(--fg)]">
                            {s.title}
                          </span>
                          <span className="block truncate font-mono text-[10.5px] text-[var(--muted)]">
                            {s.domain}
                          </span>
                        </span>
                        <ExternalLink
                          size={13}
                          className="shrink-0 text-[var(--muted)] transition-colors group-hover/row:text-[var(--accent)]"
                        />
                      </a>
                    ) : (
                      <div className="flex items-center gap-2.5 rounded-[10px] px-2 py-1.5">
                        <span className="grid size-7 shrink-0 place-items-center rounded-[8px] border border-[var(--border)] bg-[var(--bg)]">
                          <CitationFavicon source={s} size={18} />
                        </span>
                        <span className="min-w-0 flex-1">
                          <span className="block truncate text-[12.5px] font-medium leading-snug text-[var(--fg)]">
                            {s.title}
                          </span>
                          <span className="block truncate font-mono text-[10.5px] text-[var(--muted)]">
                            {s.domain}
                          </span>
                        </span>
                      </div>
                    )}
                  </li>
                ))}
              </ul>
              {sources.length > previewCount && (
                <button
                  type="button"
                  data-source
                  aria-expanded={all}
                  onClick={() => setAll((v) => !v)}
                  className={cn(
                    'mt-1 inline-flex h-7 cursor-pointer items-center rounded-full px-2.5 text-[11.5px] font-medium text-[var(--accent)] transition-colors hover:bg-[var(--card)]',
                    FOCUS_RING,
                  )}
                >
                  {all ? 'Show fewer' : `Show all ${sources.length} sources`}
                </button>
              )}
            </div>
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  )
}

// ─── 2. Approval Request (adapted from uistacks.dev/r/approval-request) ───────

export type UiStacksApprovalStatus = 'pending' | 'approved' | 'always' | 'denied'

export function UiStacksApprovalRequest({
  overline,
  title,
  description,
  warning,
  risk = 'low',
  expiry,
  details,
  icon,
  allowAlways = true,
  status: statusProp,
  defaultStatus = 'pending',
  onApprove,
  onDeny,
  className,
}: {
  overline?: string
  title: string
  description?: string
  warning?: string
  risk?: 'low' | 'high'
  expiry?: string
  details?: ReadonlyArray<{ label: string; value: string; mono?: boolean }>
  icon?: ReactNode
  allowAlways?: boolean
  status?: UiStacksApprovalStatus
  defaultStatus?: UiStacksApprovalStatus
  onApprove?: (scope: 'once' | 'always') => void
  onDeny?: () => void
  className?: string
}) {
  const [inner, setInner] = useState<UiStacksApprovalStatus>(defaultStatus)
  const status = statusProp ?? inner
  const high = risk === 'high'
  const reduce = useUiStacksReduce()
  const result =
    status === 'approved'
      ? 'Allowed once'
      : status === 'always'
        ? 'Always allowed for this tool'
        : status === 'denied'
          ? 'Denied'
          : ''

  const approve = (scope: 'once' | 'always') => {
    setInner(scope === 'once' ? 'approved' : 'always')
    onApprove?.(scope)
  }

  return (
    <motion.div
      data-uistacks="approval-request"
      layout={!reduce}
      initial={reduce ? { opacity: 0 } : { opacity: 0, y: 8, scale: 0.985 }}
      animate={{ opacity: 1, y: 0, scale: 1 }}
      transition={reduce ? { duration: 0.14 } : UISTACKS_SPRING}
      className={cn(
        'w-full max-w-[520px] rounded-[16px] border border-[var(--border)] bg-[var(--surface)] p-4 shadow-[0_10px_28px_rgba(0,0,0,0.16)]',
        className,
      )}
    >
      <div className="flex flex-wrap items-start gap-3">
        <div className="grid size-9 shrink-0 place-items-center rounded-[11px] border border-[var(--border)] bg-[var(--card)] text-[var(--fg)]">
          {icon ?? <Shield size={17} />}
        </div>
        <div className="min-w-0 flex-1">
          {overline && (
            <p className="font-mono text-[10.5px] uppercase tracking-wider text-[var(--muted)]">
              {overline}
            </p>
          )}
          <p className="mt-0.5 text-[14.5px] font-semibold leading-snug text-[var(--fg)] [overflow-wrap:anywhere]">
            {title}
          </p>
        </div>
        <span
          className={cn(
            'inline-flex h-6 shrink-0 items-center gap-1 rounded-full border px-2 font-mono text-[10.5px] font-medium',
            high
              ? 'border-[var(--destructive)]/40 bg-[color-mix(in_srgb,var(--destructive)_12%,transparent)] text-[var(--destructive)]'
              : 'border-[var(--border)] bg-[var(--card)] text-[var(--muted)]',
          )}
        >
          {high ? <TriangleAlert size={12} /> : <ShieldCheck size={12} />}
          {high ? 'High risk' : 'Low risk'}
        </span>
      </div>

      {description && (
        <p className="mt-2.5 text-[12.5px] leading-relaxed text-[var(--muted)] [overflow-wrap:anywhere]">
          {description}
        </p>
      )}

      {warning && (
        <div className="mt-2.5 flex items-start gap-2 rounded-[10px] border border-[var(--destructive)]/30 bg-[color-mix(in_srgb,var(--destructive)_10%,transparent)] px-3 py-2 text-[12px] text-[var(--destructive)]">
          <CircleAlert size={14} className="mt-0.5 shrink-0" />
          <span className="[overflow-wrap:anywhere]">{warning}</span>
        </div>
      )}

      {details && details.length > 0 && (
        <dl className="mt-3 grid grid-cols-[minmax(84px,auto)_1fr] gap-x-4 gap-y-1.5 rounded-[12px] border border-[var(--border)]/80 bg-[var(--bg)]/70 p-3 text-[12px]">
          {details.map((d, i) => (
            <div key={`${d.label}-${i}`} className="contents">
              <dt className="text-[var(--muted)]">{d.label}</dt>
              <dd
                className={cn(
                  'min-w-0 text-[var(--fg)] [overflow-wrap:anywhere]',
                  d.mono && 'font-mono text-[11.5px]',
                )}
              >
                {d.value}
              </dd>
            </div>
          ))}
        </dl>
      )}

      {expiry && status === 'pending' && (
        <p className="mt-2.5 flex items-center gap-1.5 font-mono text-[11px] text-[var(--muted)]">
          <Clock size={12.5} className="shrink-0" />
          <span className="tabular-nums">{expiry}</span>
        </p>
      )}

      <div className="mt-3.5 flex min-h-8 items-center gap-2">
        <AnimatePresence mode="popLayout" initial={false}>
          {status === 'pending' ? (
            <motion.div
              key="pending"
              initial={reduce ? { opacity: 0 } : { opacity: 0, y: 5 }}
              animate={{ opacity: 1, y: 0 }}
              exit={reduce ? { opacity: 0 } : { opacity: 0, y: -5 }}
              transition={UISTACKS_SPRING}
              className="flex w-full flex-wrap items-center gap-1.5"
            >
              <button
                type="button"
                onClick={() => {
                  setInner('denied')
                  onDeny?.()
                }}
                className={cn(
                  'mr-auto inline-flex h-8 cursor-pointer items-center rounded-full border border-[var(--border)] bg-[var(--card)] px-3 text-[12px] font-medium text-[var(--fg)] transition-colors hover:border-[var(--destructive)]/50 hover:text-[var(--destructive)]',
                  FOCUS_RING,
                )}
              >
                Deny
              </button>
              {allowAlways && !high && (
                <button
                  type="button"
                  onClick={() => approve('always')}
                  className={cn(
                    'inline-flex h-8 cursor-pointer items-center rounded-full border border-[var(--border)] bg-[var(--card)] px-3 text-[12px] font-medium text-[var(--fg)] transition-colors hover:border-[var(--accent)]/50',
                    FOCUS_RING,
                  )}
                >
                  Always allow
                </button>
              )}
              <button
                type="button"
                onClick={() => approve('once')}
                className={cn(
                  'inline-flex h-8 cursor-pointer items-center rounded-full bg-[var(--accent)] px-3.5 text-[12px] font-medium text-[var(--primary-fg)] transition-opacity hover:opacity-92',
                  FOCUS_RING,
                )}
              >
                Allow once
              </button>
            </motion.div>
          ) : (
            <motion.div
              key={status}
              initial={reduce ? { opacity: 0 } : { opacity: 0, y: 5 }}
              animate={{ opacity: 1, y: 0 }}
              exit={reduce ? { opacity: 0 } : { opacity: 0, y: -5 }}
              transition={UISTACKS_SPRING}
              className={cn(
                'inline-flex items-center gap-2 text-[12.5px] font-medium',
                status === 'denied' ? 'text-[var(--muted)]' : 'text-[var(--fg)]',
              )}
            >
              <span
                className={cn(
                  'grid size-6 place-items-center rounded-full border',
                  status === 'denied'
                    ? 'border-[var(--border)] bg-[var(--card)] text-[var(--muted)]'
                    : 'border-[var(--accent)]/45 bg-[color-mix(in_srgb,var(--accent)_14%,transparent)] text-[var(--accent)]',
                )}
              >
                <DrawnMark kind={status === 'denied' ? 'cross' : 'check'} reduce={reduce} />
              </span>
              <span>{result}</span>
            </motion.div>
          )}
        </AnimatePresence>
      </div>
    </motion.div>
  )
}

// ─── 3. Generation Progress (adapted from uistacks.dev/r/generation-progress) ─

export type UiStacksGenerationStatus = 'queued' | 'generating' | 'done' | 'failed' | 'canceled'

const DEFAULT_GEN_STAGES = ['Analyzing', 'Tooling', 'Drafting', 'Finalizing']

export function UiStacksGenerationProgress({
  title,
  doneTitle,
  status = 'generating',
  stages = DEFAULT_GEN_STAGES,
  stage = 1,
  progress = 0.56,
  output = '',
  tokens,
  elapsedLabel,
  onCancel,
  onRetry,
  className,
}: {
  title: string
  doneTitle?: string
  status?: UiStacksGenerationStatus
  stages?: readonly string[]
  stage?: number
  progress?: number
  output?: string
  tokens?: number
  elapsedLabel?: string
  onCancel?: () => void
  onRetry?: () => void
  className?: string
}) {
  const reduce = useUiStacksReduce()
  const [ownElapsed, setOwnElapsed] = useState(0)
  const [copied, setCopied] = useState(false)
  const [open, setOpen] = useState(false)

  useEffect(() => {
    if (elapsedLabel || status !== 'generating') return
    const timer = window.setInterval(() => setOwnElapsed((s) => s + 1), 1000)
    return () => window.clearInterval(timer)
  }, [elapsedLabel, status])

  const last = Math.max(0, stages.length - 1)
  const at = Math.min(Math.max(0, stage), last)
  const pct = status === 'done' ? 1 : Math.min(1, Math.max(0.05, progress))
  const running = status === 'generating' || status === 'queued'
  const stageName = stages[at] ?? 'Working'
  const clockStr = elapsedLabel || formatClock(ownElapsed)

  const reach = (i: number) =>
    i <= 0
      ? '0%'
      : i >= last
        ? 'calc(100% - 12px)'
        : `calc(${((i + 0.5) / stages.length) * 100}% - 6px)`

  return (
    <motion.section
      layout={!reduce}
      transition={UISTACKS_SPRING}
      className={cn(
        'w-full max-w-[460px] overflow-hidden rounded-[15px] border border-[var(--border)] bg-[var(--surface)] p-3.5 shadow-[0_8px_24px_rgba(0,0,0,0.14)]',
        className,
      )}
    >
      <div className="flex items-center gap-2.5">
        <span
          className={cn(
            'grid size-8 shrink-0 place-items-center rounded-[10px] border',
            status === 'failed'
              ? 'border-[var(--destructive)]/40 bg-[color-mix(in_srgb,var(--destructive)_12%,transparent)] text-[var(--destructive)]'
              : 'border-[var(--accent)]/35 bg-[color-mix(in_srgb,var(--accent)_12%,var(--card))] text-[var(--accent)]',
          )}
        >
          {status === 'done' ? (
            <DrawnCheck reduce={reduce} size={15} />
          ) : status === 'failed' ? (
            <CircleAlert size={15} />
          ) : (
            <Sparkles size={15} className={running && !reduce ? 'animate-pulse' : ''} />
          )}
        </span>

        <div className="min-w-0 flex-1">
          <p className="truncate text-[13px] font-medium text-[var(--fg)]">
            {status === 'done' ? (doneTitle ?? title) : title}
          </p>
          <p className="truncate font-mono text-[10.5px] text-[var(--muted)]">
            {status === 'done'
              ? `Done · ${clockStr}${tokens !== undefined ? ` · ${tokens.toLocaleString()} tok` : ''}`
              : `${stageName} · ${clockStr}`}
          </p>
        </div>

        {running && onCancel && (
          <button
            type="button"
            onClick={onCancel}
            className="h-7 cursor-pointer rounded-full border border-[var(--border)] bg-[var(--card)] px-2.5 text-[11px] font-medium text-[var(--fg)] hover:border-[var(--accent)]/50"
          >
            Cancel
          </button>
        )}
        {(status === 'failed' || status === 'canceled') && onRetry && (
          <button
            type="button"
            onClick={onRetry}
            className="inline-flex h-7 cursor-pointer items-center gap-1 rounded-full bg-[var(--accent)] px-2.5 text-[11px] font-medium text-[var(--primary-fg)]"
          >
            <RefreshCw size={11} />
            Retry
          </button>
        )}
        {status === 'done' && output && (
          <div className="flex items-center gap-1">
            <button
              type="button"
              aria-label="Copy output"
              onClick={() => {
                void navigator.clipboard?.writeText(output).catch(() => {})
                setCopied(true)
                window.setTimeout(() => setCopied(false), 1400)
              }}
              className="grid size-7 cursor-pointer place-items-center rounded-full border border-[var(--border)] bg-[var(--card)] text-[var(--muted)] hover:text-[var(--fg)]"
            >
              {copied ? <Check size={12} className="text-[var(--accent)]" /> : <Copy size={12} />}
            </button>
            <button
              type="button"
              onClick={() => setOpen((v) => !v)}
              className="inline-flex h-7 cursor-pointer items-center gap-1 rounded-full border border-[var(--border)] bg-[var(--card)] px-2.5 text-[11px] font-medium text-[var(--fg)]"
            >
              {open ? 'Hide' : 'Show'}
            </button>
          </div>
        )}
      </div>

      {status !== 'done' && (
        <div className="mt-3 flex flex-col gap-2.5">
          <ol className="relative flex items-start justify-between" aria-label="Generation stages">
            <span
              className="absolute left-[6px] right-[6px] top-[5px] h-[2px] rounded-full bg-[var(--border)]"
              aria-hidden="true"
            />
            <motion.span
              className="absolute left-[6px] top-[5px] h-[2px] rounded-full bg-[var(--accent)]"
              initial={false}
              animate={{ width: reach(status === 'queued' ? 0 : at) }}
              transition={reduce ? { duration: 0 } : { duration: 0.55, ease: UISTACKS_EASE }}
              aria-hidden="true"
            />
            {stages.map((s, i) => {
              const done = i < at
              const isCurrent = i === at && status === 'generating'
              return (
                <li
                  key={s}
                  className={cn(
                    'relative flex min-w-0 flex-1 flex-col gap-1',
                    i === 0 ? 'items-start' : i === last ? 'items-end' : 'items-center',
                  )}
                >
                  <span className="relative grid size-3 place-items-center">
                    {isCurrent && !reduce && (
                      <motion.span
                        className="absolute inset-0 rounded-full bg-[var(--accent)]/35"
                        animate={{ scale: [1, 2.2], opacity: [0.75, 0] }}
                        transition={{ duration: 1.35, repeat: Infinity, ease: 'easeOut' }}
                      />
                    )}
                    <span
                      className={cn(
                        'relative grid size-3 place-items-center rounded-full border',
                        done
                          ? 'border-[var(--fg)] bg-[var(--fg)] text-[var(--bg)]'
                          : isCurrent
                            ? 'border-[var(--accent)] bg-[var(--accent)]'
                            : 'border-[var(--border-strong)] bg-[var(--surface)]',
                      )}
                    >
                      {done && <DrawnCheck reduce={reduce} size={9} />}
                    </span>
                  </span>
                  <span
                    className={cn(
                      'max-w-full truncate font-mono text-[10px]',
                      isCurrent
                        ? 'font-semibold text-[var(--accent)]'
                        : done
                          ? 'text-[var(--fg)]'
                          : 'text-[var(--muted)]',
                    )}
                  >
                    {s}
                  </span>
                </li>
              )
            })}
          </ol>

          <div className="flex items-center gap-2.5">
            <div className="relative h-1.5 flex-1 overflow-hidden rounded-full bg-[var(--border)]">
              <motion.span
                className="absolute inset-y-0 left-0 rounded-full bg-[var(--accent)]"
                initial={false}
                animate={{ width: `${Math.round(pct * 100)}%` }}
                transition={reduce ? { duration: 0 } : { duration: 0.45, ease: UISTACKS_EASE }}
              />
            </div>
            <span className="w-8 text-right font-mono text-[10.5px] font-medium text-[var(--fg)]">
              <RollingNumber value={Math.round(pct * 100)} reduce={reduce} suffix="%" />
            </span>
          </div>
        </div>
      )}

      {status === 'done' && open && output && (
        <div className="mt-2.5 max-h-40 overflow-y-auto rounded-[10px] border border-[var(--border)] bg-[var(--bg)] p-2.5 text-[12px] leading-relaxed text-[var(--fg)] whitespace-pre-wrap">
          {output}
        </div>
      )}
    </motion.section>
  )
}

// ─── 4. Thinking State ────────────────────────────────────────────────────────

export function UiStacksThinkingState({
  label = 'Thinking through next step',
  elapsedLabel,
  active = true,
  className,
}: {
  label?: string
  elapsedLabel?: string
  active?: boolean
  className?: string
}) {
  const reduce = useUiStacksReduce()
  return (
    <div
      className={cn(
        'inline-flex max-w-full items-center gap-2 rounded-full border border-[var(--border)] bg-[var(--surface)] px-3 py-1.5',
        className,
      )}
    >
      <span className="relative grid size-2.5 shrink-0 place-items-center">
        {active && !reduce && (
          <motion.span
            className="absolute inset-0 rounded-full bg-[var(--accent)]/40"
            animate={{ scale: [1, 2.3], opacity: [0.8, 0] }}
            transition={{ duration: 1.4, repeat: Infinity, ease: 'easeOut' }}
          />
        )}
        <span className="size-2 rounded-full bg-[var(--accent)]" />
      </span>
      <AnimatePresence mode="wait" initial={false}>
        <motion.span
          key={label}
          initial={reduce ? { opacity: 0 } : { opacity: 0, y: 4, filter: 'blur(2px)' }}
          animate={{ opacity: 1, y: 0, filter: 'blur(0px)' }}
          exit={reduce ? { opacity: 0 } : { opacity: 0, y: -4, filter: 'blur(2px)' }}
          transition={{ duration: reduce ? 0 : 0.22, ease: UISTACKS_EASE }}
          className="truncate text-[12.5px] font-medium text-[var(--fg)]"
        >
          {label}
        </motion.span>
      </AnimatePresence>
      {elapsedLabel && (
        <span className="shrink-0 border-l border-[var(--border)] pl-2 font-mono text-[10.5px] tabular-nums text-[var(--muted)]">
          {elapsedLabel}
        </span>
      )}
    </div>
  )
}

// ─── 5. Typing Indicator ──────────────────────────────────────────────────────

export function UiStacksTypingIndicator({
  label,
  elapsedLabel,
  className,
}: {
  label?: string
  elapsedLabel?: string
  className?: string
}) {
  const reduce = useUiStacksReduce()
  return (
    <div
      className={cn(
        'inline-flex max-w-full items-center gap-2 rounded-full border border-[var(--border)] bg-[var(--card)] px-3 py-1.5',
        className,
      )}
      role="status"
      aria-label={label || 'Assistant is responding'}
    >
      <span className="inline-flex items-center gap-1" aria-hidden="true">
        {[0, 1, 2].map((i) => (
          <motion.span
            key={i}
            className="size-1.5 rounded-full bg-[var(--accent)]"
            animate={reduce ? undefined : { y: [0, -3.5, 0], opacity: [0.4, 1, 0.4] }}
            transition={{
              duration: 0.9,
              repeat: Infinity,
              delay: i * 0.14,
              ease: 'easeInOut',
            }}
          />
        ))}
      </span>
      {label && <span className="truncate text-[12px] text-[var(--muted)]">{label}</span>}
      {elapsedLabel && (
        <span className="shrink-0 font-mono text-[10.5px] tabular-nums text-[var(--muted)]/85">
          {elapsedLabel}
        </span>
      )}
    </div>
  )
}

// ─── 6. Clarifying Question ───────────────────────────────────────────────────

export interface UiStacksQuestionOption {
  id: string
  label: string
  description?: string
  recommended?: boolean
}

export function UiStacksClarifyingQuestion({
  overline = 'Clarification needed',
  question,
  context,
  options,
  multi = false,
  allowCustom = true,
  onSubmit,
  className,
}: {
  overline?: string
  question: string
  context?: string
  options: readonly UiStacksQuestionOption[]
  multi?: boolean
  allowCustom?: boolean
  onSubmit: (selectedIds: string[], customText?: string) => void
  className?: string
}) {
  const reduce = useUiStacksReduce()
  const [selected, setSelected] = useState<string[]>(() => {
    const rec = options.find((o) => o.recommended)
    return rec ? [rec.id] : []
  })
  const [custom, setCustom] = useState('')

  const toggle = (optId: string) => {
    setSelected((prev) => {
      if (!multi) return [optId]
      return prev.includes(optId) ? prev.filter((x) => x !== optId) : [...prev, optId]
    })
  }

  return (
    <motion.div
      data-uistacks="clarifying-question"
      initial={reduce ? { opacity: 0 } : { opacity: 0, y: 6 }}
      animate={{ opacity: 1, y: 0 }}
      transition={UISTACKS_SPRING}
      className={cn(
        'w-full max-w-[560px] rounded-[16px] border border-[var(--border)] bg-[var(--surface)] p-4 shadow-[0_8px_24px_rgba(0,0,0,0.14)]',
        className,
      )}
    >
      <div className="flex items-center justify-between gap-2">
        <span className="inline-flex items-center gap-1.5 font-mono text-[10.5px] font-semibold uppercase tracking-wider text-[var(--accent)]">
          <Sparkles size={12} />
          {overline}
        </span>
        {multi && (
          <span className="font-mono text-[10px] text-[var(--muted)]">Select one or more</span>
        )}
      </div>

      <p className="mt-1.5 text-[14px] font-semibold leading-snug text-[var(--fg)]">{question}</p>
      {context && <p className="mt-1 text-[12px] leading-relaxed text-[var(--muted)]">{context}</p>}

      <div className="mt-3 flex flex-col gap-1.5">
        {options.map((opt, idx) => {
          const active = selected.includes(opt.id)
          return (
            <button
              key={opt.id}
              type="button"
              onClick={() => toggle(opt.id)}
              className={cn(
                'flex w-full cursor-pointer items-start gap-2.5 rounded-[12px] border px-3 py-2.5 text-left transition-colors',
                FOCUS_RING,
                active
                  ? 'border-[var(--accent)]/60 bg-[color-mix(in_srgb,var(--accent)_10%,var(--card))] text-[var(--fg)]'
                  : 'border-[var(--border)] bg-[var(--card)]/70 text-[var(--fg)] hover:border-[var(--border-strong)]',
              )}
            >
              <span
                className={cn(
                  'mt-0.5 grid size-5 shrink-0 place-items-center rounded-[6px] border font-mono text-[10px] font-semibold',
                  active
                    ? 'border-[var(--accent)] bg-[var(--accent)] text-[var(--primary-fg)]'
                    : 'border-[var(--border)] bg-[var(--bg)] text-[var(--muted)]',
                )}
              >
                {active ? <Check size={11} /> : idx + 1}
              </span>
              <span className="min-w-0 flex-1">
                <span className="flex flex-wrap items-center gap-1.5 text-[12.5px] font-medium">
                  <span>{opt.label}</span>
                  {opt.recommended && (
                    <span className="rounded-full border border-[var(--accent)]/40 px-1.5 py-px font-mono text-[9.5px] text-[var(--accent)]">
                      Recommended
                    </span>
                  )}
                </span>
                {opt.description && (
                  <span className="mt-0.5 block text-[11.5px] leading-snug text-[var(--muted)]">
                    {opt.description}
                  </span>
                )}
              </span>
            </button>
          )
        })}
      </div>

      <div className="mt-3 flex flex-wrap items-center gap-2">
        {allowCustom && (
          <input
            value={custom}
            onChange={(e) => setCustom(e.target.value)}
            placeholder="Or type a custom answer..."
            className={cn(
              'min-w-[180px] flex-1 rounded-full border border-[var(--border)] bg-[var(--bg)] px-3 py-1.5 text-[12px] text-[var(--fg)] placeholder:text-[var(--muted)]',
              FOCUS_RING,
            )}
          />
        )}
        <button
          type="button"
          disabled={selected.length === 0 && !custom.trim()}
          onClick={() => onSubmit(selected, custom.trim() || undefined)}
          className={cn(
            'inline-flex h-8 cursor-pointer items-center gap-1.5 rounded-full bg-[var(--accent)] px-3.5 text-[12px] font-medium text-[var(--primary-fg)] disabled:cursor-not-allowed disabled:opacity-45',
            FOCUS_RING,
          )}
        >
          Confirm
        </button>
      </div>
    </motion.div>
  )
}

// ─── 7. Web Search Progress ───────────────────────────────────────────────────

export interface UiStacksWebResult {
  title: string
  url: string
  domain?: string
  snippet?: string
}

export function UiStacksWebSearchProgress({
  query,
  results = [],
  isSearching = false,
  className,
}: {
  query: string
  results?: readonly UiStacksWebResult[]
  isSearching?: boolean
  className?: string
}) {
  const [expanded, setExpanded] = useState(false)
  const stages = ['Searching', 'Reading sources', 'Synthesizing']
  const activeStage = isSearching ? (results.length > 0 ? 1 : 0) : 2

  const domains = useMemo(() => {
    const seen = new Set<string>()
    const out: string[] = []
    for (const r of results) {
      let host = r.domain || ''
      if (!host) {
        try {
          host = new URL(r.url).hostname.replace(/^www\./, '')
        } catch {
          host = r.url.slice(0, 24)
        }
      }
      if (host && !seen.has(host)) {
        seen.add(host)
        out.push(host)
      }
    }
    return out
  }, [results])

  return (
    <div
      className={cn(
        'w-full max-w-[540px] rounded-[14px] border border-[var(--border)] bg-[var(--surface)] p-3',
        className,
      )}
    >
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex min-w-0 items-center gap-2">
          <span className="grid size-6 shrink-0 place-items-center rounded-full border border-[var(--border)] bg-[var(--card)] text-[var(--accent)]">
            <Search size={12.5} className={isSearching ? 'animate-pulse' : ''} />
          </span>
          <span className="truncate text-[12.5px] font-medium text-[var(--fg)]">{query}</span>
        </div>
        <span className="rounded-full border border-[var(--border)] bg-[var(--bg)] px-2 py-0.5 font-mono text-[10px] text-[var(--muted)]">
          {isSearching ? stages[activeStage] : `${results.length} sources`}
        </span>
      </div>

      <div className="mt-2.5 flex items-center gap-1.5">
        {stages.map((st, idx) => (
          <div key={st} className="flex min-w-0 flex-1 flex-col gap-1">
            <div className="h-1 w-full overflow-hidden rounded-full bg-[var(--border)]">
              <div
                className="h-full rounded-full transition-all duration-300"
                style={{
                  width: idx < activeStage ? '100%' : idx === activeStage ? (isSearching ? '60%' : '100%') : '0%',
                  backgroundColor: 'var(--accent)',
                }}
              />
            </div>
            <span
              className={cn(
                'truncate font-mono text-[9.5px]',
                idx <= activeStage ? 'text-[var(--fg)]' : 'text-[var(--muted)]',
              )}
            >
              {st}
            </span>
          </div>
        ))}
      </div>

      {domains.length > 0 && (
        <div className="mt-2.5 flex flex-wrap items-center gap-1.5">
          {domains.slice(0, 5).map((host) => (
            <span
              key={host}
              className="inline-flex items-center gap-1 rounded-full border border-[var(--border)] bg-[var(--card)] px-2 py-0.5 font-mono text-[10px] text-[var(--muted)]"
            >
              <Globe size={10} className="text-[var(--accent)]" />
              {host}
            </span>
          ))}
          {results.length > 0 && (
            <button
              type="button"
              onClick={() => setExpanded((v) => !v)}
              className="ml-auto inline-flex cursor-pointer items-center gap-1 font-mono text-[10.5px] text-[var(--accent)] hover:underline"
            >
              {expanded ? 'Hide list' : `Inspect ${results.length}`}
              <ChevronDown
                size={12}
                className={cn('transition-transform', expanded && 'rotate-180')}
              />
            </button>
          )}
        </div>
      )}

      {expanded && results.length > 0 && (
        <ul className="mt-2.5 flex flex-col gap-1 border-t border-[var(--border)]/70 pt-2">
          {results.map((r, i) => (
            <li key={`${r.url}-${i}`}>
              <a
                href={r.url}
                target="_blank"
                rel="noreferrer"
                className="group flex items-center justify-between gap-2 rounded-[8px] px-2 py-1 text-[12px] hover:bg-[var(--card)]"
              >
                <span className="min-w-0 truncate text-[var(--fg)] group-hover:text-[var(--accent)]">
                  {r.title || r.url}
                </span>
                <ExternalLink size={11.5} className="shrink-0 text-[var(--muted)]" />
              </a>
            </li>
          ))}
        </ul>
      )}
    </div>
  )
}

// ─── 8. Streaming Table ───────────────────────────────────────────────────────

export function UiStacksStreamingTable({
  columns,
  rows,
  title,
  className,
}: {
  columns: readonly string[]
  rows: readonly (readonly string[])[]
  title?: string
  className?: string
}) {
  const reduce = useUiStacksReduce()
  const [query, setQuery] = useState('')

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase()
    if (!q) return rows
    return rows.filter((r) => r.some((cell) => cell.toLowerCase().includes(q)))
  }, [rows, query])

  return (
    <div
      data-uistacks="streaming-table"
      className={cn(
        'my-2.5 w-full overflow-hidden rounded-[14px] border border-[var(--border)] bg-[var(--surface)]',
        className,
      )}
    >
      <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border)] px-3 py-2">
        <div className="flex items-center gap-2">
          <span className="text-[12px] font-medium text-[var(--fg)]">{title || 'Data Table'}</span>
          <span className="rounded-full border border-[var(--border)] bg-[var(--bg)] px-2 py-px font-mono text-[10px] tabular-nums text-[var(--muted)]">
            {filtered.length} rows
          </span>
        </div>
        {rows.length > 3 && (
          <div className="relative">
            <Search
              size={11.5}
              className="pointer-events-none absolute left-2.5 top-1/2 -translate-y-1/2 text-[var(--muted)]"
            />
            <input
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder="Filter..."
              className={cn(
                'h-6 w-32 rounded-full border border-[var(--border)] bg-[var(--bg)] pl-7 pr-2.5 text-[11px] text-[var(--fg)] placeholder:text-[var(--muted)]',
                FOCUS_RING,
              )}
            />
          </div>
        )}
      </div>

      <div className="max-w-full overflow-x-auto">
        <table className="w-full border-collapse text-left text-[12px]">
          <thead className="sticky top-0 z-10 bg-[color-mix(in_srgb,var(--fg)_5%,var(--surface))]">
            <tr>
              {columns.map((col, idx) => (
                <th
                  key={`${col}-${idx}`}
                  className="sticky top-0 z-10 border-b border-[var(--border)] bg-[color-mix(in_srgb,var(--fg)_5%,var(--surface))] px-3 py-2 font-mono text-[10.5px] font-semibold uppercase tracking-wider text-[var(--muted)]"
                >
                  {col}
                </th>
              ))}
            </tr>
          </thead>
          <tbody>
            {filtered.map((row, rIdx) => (
              <motion.tr
                key={rIdx}
                initial={reduce ? false : { opacity: 0, y: 3 }}
                animate={{ opacity: 1, y: 0 }}
                transition={{ duration: reduce ? 0 : 0.16, delay: reduce ? 0 : Math.min(rIdx * 0.025, 0.25) }}
                className="border-b border-[var(--border)]/50 last:border-b-0 transition-colors hover:bg-[var(--card)]/60"
              >
                {row.map((cell, cIdx) => (
                  <td
                    key={cIdx}
                    className="px-3 py-2 text-[var(--fg)] tabular-nums [overflow-wrap:anywhere]"
                  >
                    {cell}
                  </td>
                ))}
              </motion.tr>
            ))}
          </tbody>
        </table>
      </div>
    </div>
  )
}

// ─── 9. Memory Toast ──────────────────────────────────────────────────────────

export function UiStacksMemoryToast({
  message,
  meta,
  tone = 'info',
  onDismiss,
  className,
}: {
  message: string
  meta?: string
  tone?: 'info' | 'success' | 'error'
  onDismiss?: () => void
  className?: string
}) {
  const reduce = useUiStacksReduce()
  return (
    <motion.div
      initial={reduce ? { opacity: 0 } : { opacity: 0, y: -8, scale: 0.96 }}
      animate={{ opacity: 1, y: 0, scale: 1 }}
      exit={reduce ? { opacity: 0 } : { opacity: 0, y: -6, scale: 0.97 }}
      transition={UISTACKS_SPRING}
      className={cn(
        'inline-flex max-w-[440px] items-center gap-2.5 rounded-full border bg-[var(--surface)] py-1.5 pl-2 pr-3 shadow-[0_12px_32px_rgba(0,0,0,0.28)]',
        tone === 'error'
          ? 'border-[var(--destructive)]/50'
          : 'border-[var(--border)]',
        className,
      )}
    >
      <span
        className={cn(
          'grid size-6 shrink-0 place-items-center rounded-full',
          tone === 'error'
            ? 'bg-[color-mix(in_srgb,var(--destructive)_16%,transparent)] text-[var(--destructive)]'
            : 'bg-[color-mix(in_srgb,var(--accent)_16%,transparent)] text-[var(--accent)]',
        )}
      >
        {tone === 'error' ? <CircleAlert size={13} /> : <Brain size={13} />}
      </span>
      <div className="min-w-0 flex-1">
        <p className="truncate text-[12px] font-medium text-[var(--fg)]">{message}</p>
        {meta && <p className="truncate font-mono text-[10px] text-[var(--muted)]">{meta}</p>}
      </div>
      {onDismiss && (
        <button
          type="button"
          aria-label="Dismiss notification"
          onClick={onDismiss}
          className="grid size-5 shrink-0 cursor-pointer place-items-center rounded-full text-[var(--muted)] hover:bg-[var(--card)] hover:text-[var(--fg)]"
        >
          <X size={11.5} />
        </button>
      )}
    </motion.div>
  )
}
