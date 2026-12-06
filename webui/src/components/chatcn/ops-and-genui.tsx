import { memo, useState } from 'react'
import {
  BookOpen,
  Braces,
  Check,
  CheckCircle2,
  ChevronDown,
  CircleX,
  Clock,
  Copy,
  ExternalLink,
  FileText,
  GitBranch,
  GitCommitHorizontal,
  Loader2,
  Package,
  Rocket,
  Sparkles,
  Terminal,
} from 'lucide-react'
import { cn } from '@/lib/utils'
import { safeHref } from '@/components/assistant-ui/utils/href'
import { ChatCnAnsiOutput, ChatCnJsonViewer } from './conversation-and-markdown'

/* ============================================================================
 * 1. ChatCnTerminal (`terminal.json`)
 * ========================================================================== */

export const ChatCnTerminal = memo(function ChatCnTerminal({
  command,
  output,
  cwd,
  exitCode = 0,
  durationLabel,
  className,
}: {
  command?: string
  output: string
  cwd?: string
  exitCode?: number | null
  durationLabel?: string
  className?: string
}) {
  const [copied, setCopied] = useState(false)
  const failed = exitCode !== null && exitCode !== 0

  return (
    <div
      data-slot="chatcn-terminal"
      className={cn(
        'my-2.5 overflow-hidden rounded-[var(--radius)] border border-[var(--border)] bg-[var(--surface)]',
        className,
      )}
    >
      <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border)] bg-[var(--card)]/75 px-3 py-1.5 font-mono text-[11px]">
        <div className="flex min-w-0 items-center gap-2">
          <Terminal size={12.5} style={{ color: failed ? 'var(--destructive)' : 'var(--accent)' }} />
          <span className="truncate font-medium text-[var(--fg)]">{cwd || 'shell'}</span>
          {exitCode !== null && (
            <span
              className="rounded px-1.5 py-px text-[9.5px] font-semibold"
              style={{
                backgroundColor: failed
                  ? 'color-mix(in srgb, var(--destructive) 14%, transparent)'
                  : 'color-mix(in srgb, var(--accent) 13%, transparent)',
                color: failed ? 'var(--destructive)' : 'var(--accent)',
              }}
            >
              exit {exitCode}
            </span>
          )}
        </div>
        <div className="flex items-center gap-2 text-[var(--muted)]">
          {durationLabel && <span className="tabular-nums text-[10px]">{durationLabel}</span>}
          <button
            type="button"
            onClick={() => {
              const payload = command ? `$ ${command}\n${output}` : output
              if (navigator.clipboard?.writeText) void navigator.clipboard.writeText(payload)
              setCopied(true)
              window.setTimeout(() => setCopied(false), 1200)
            }}
            className="inline-flex cursor-pointer items-center gap-1 rounded border border-[var(--border)] bg-[var(--bg)] px-2 py-0.5 text-[10px] text-[var(--fg)]"
          >
            {copied ? <Check size={10} style={{ color: 'var(--accent)' }} /> : <Copy size={10} />}
            <span>{copied ? 'Copied' : 'Copy'}</span>
          </button>
        </div>
      </div>

      <div className="max-h-72 overflow-auto bg-[var(--bg)]/85 p-3 font-mono text-[11.5px]">
        {command && (
          <div className="mb-2 flex items-start gap-1.5 text-[var(--fg)]">
            <span className="select-none text-[var(--accent)]">$</span>
            <span className="break-all font-medium">{command}</span>
          </div>
        )}
        <ChatCnAnsiOutput text={output || '(no output)'} />
      </div>
    </div>
  )
})

/* ============================================================================
 * 2. ChatCnCommitCard (`commit-card.json`)
 * ========================================================================== */

export interface CommitCardSpec {
  sha: string
  message: string
  author?: string
  branch?: string
  timestamp?: string
  filesChanged?: number
  additions?: number
  deletions?: number
}

export const ChatCnCommitCard = memo(function ChatCnCommitCard({
  commit,
  className,
}: {
  commit: CommitCardSpec
  className?: string
}) {
  const [copied, setCopied] = useState(false)
  const shortSha = commit.sha.slice(0, 7)

  return (
    <div
      data-slot="chatcn-commit-card"
      className={cn(
        'my-2.5 flex flex-col gap-2 rounded-[var(--radius)] border border-[var(--border)] bg-[var(--surface)] p-3 text-[12px]',
        className,
      )}
    >
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex items-center gap-2">
          <GitCommitHorizontal size={14} style={{ color: 'var(--accent)' }} />
          <button
            type="button"
            onClick={() => {
              if (navigator.clipboard?.writeText) void navigator.clipboard.writeText(commit.sha)
              setCopied(true)
              window.setTimeout(() => setCopied(false), 1200)
            }}
            className="inline-flex cursor-pointer items-center gap-1 rounded border border-[var(--border)] bg-[var(--card)] px-1.5 py-0.5 font-mono text-[10.5px] font-semibold text-[var(--accent)]"
          >
            <span>{shortSha}</span>
            {copied ? <Check size={9.5} /> : <Copy size={9.5} className="text-[var(--muted)]" />}
          </button>
          {commit.branch && (
            <span className="inline-flex items-center gap-1 rounded-full border border-[var(--border)] bg-[var(--card)]/70 px-2 py-0.5 font-mono text-[10px] text-[var(--muted)]">
              <GitBranch size={10} />
              {commit.branch}
            </span>
          )}
        </div>
        {commit.timestamp && (
          <span className="font-mono text-[10px] text-[var(--muted)]">{commit.timestamp}</span>
        )}
      </div>

      <p className="font-medium leading-snug text-[var(--fg)]">{commit.message}</p>

      <div className="flex flex-wrap items-center justify-between gap-2 border-t border-[var(--border)]/65 pt-2 font-mono text-[10.5px] text-[var(--muted)]">
        <span>{commit.author || 'git commit'}</span>
        <div className="flex items-center gap-2 tabular-nums">
          {commit.filesChanged !== undefined && <span>{commit.filesChanged} files</span>}
          {commit.additions !== undefined && (
            <span style={{ color: 'var(--accent)' }}>+{commit.additions}</span>
          )}
          {commit.deletions !== undefined && (
            <span style={{ color: 'var(--destructive)' }}>-{commit.deletions}</span>
          )}
        </div>
      </div>
    </div>
  )
})

/* ============================================================================
 * 3. ChatCnTestResults (`test-results.json`)
 * ========================================================================== */

export interface TestCaseItem {
  name: string
  status: 'passed' | 'failed' | 'skipped'
  durationMs?: number
  error?: string
}

export interface TestSuiteSpec {
  suite: string
  passed: number
  failed: number
  skipped?: number
  durationLabel?: string
  cases: readonly TestCaseItem[]
}

export const ChatCnTestResults = memo(function ChatCnTestResults({
  report,
  className,
}: {
  report: TestSuiteSpec
  className?: string
}) {
  const [open, setOpen] = useState(report.failed > 0 || report.cases.length <= 8)
  const total = Math.max(1, report.passed + report.failed + (report.skipped ?? 0))
  const passPct = Math.round((report.passed / total) * 100)

  return (
    <div
      data-slot="chatcn-test-results"
      className={cn(
        'my-2.5 overflow-hidden rounded-[var(--radius)] border border-[var(--border)] bg-[var(--surface)]',
        className,
      )}
    >
      <button
        type="button"
        onClick={() => setOpen((v) => !v)}
        className="flex w-full cursor-pointer items-center justify-between gap-2 bg-[var(--card)]/70 px-3 py-2 text-left"
      >
        <div className="flex min-w-0 items-center gap-2">
          {report.failed > 0 ? (
            <CircleX size={14} style={{ color: 'var(--destructive)' }} />
          ) : (
            <CheckCircle2 size={14} style={{ color: 'var(--accent)' }} />
          )}
          <span className="truncate font-mono text-[12px] font-semibold text-[var(--fg)]">
            {report.suite}
          </span>
        </div>
        <div className="flex shrink-0 items-center gap-2 font-mono text-[10.5px] tabular-nums">
          <span style={{ color: 'var(--accent)' }}>{report.passed} passed</span>
          {report.failed > 0 && (
            <span style={{ color: 'var(--destructive)' }}>{report.failed} failed</span>
          )}
          {report.durationLabel && <span className="text-[var(--muted)]">{report.durationLabel}</span>}
          <ChevronDown
            size={12.5}
            className={cn('text-[var(--muted)] transition-transform', open && 'rotate-180')}
          />
        </div>
      </button>

      <div className="h-1 w-full bg-[var(--card)]">
        <div
          className="h-full transition-[width] duration-300"
          style={{
            width: `${passPct}%`,
            backgroundColor: report.failed > 0 ? 'var(--destructive)' : 'var(--accent)',
          }}
        />
      </div>

      {open && report.cases.length > 0 && (
        <div className="flex flex-col divide-y divide-[var(--border)]/50 px-3 py-1">
          {report.cases.map((tc, i) => (
            <div key={i} className="flex flex-col gap-1 py-1.5 text-[11.5px]">
              <div className="flex items-center justify-between gap-2">
                <span className="inline-flex min-w-0 items-center gap-1.5 font-mono">
                  {tc.status === 'failed' ? (
                    <CircleX size={12} style={{ color: 'var(--destructive)' }} />
                  ) : (
                    <Check size={12} style={{ color: 'var(--accent)' }} />
                  )}
                  <span className="truncate text-[var(--fg)]">{tc.name}</span>
                </span>
                {tc.durationMs !== undefined && (
                  <span className="shrink-0 font-mono text-[10px] tabular-nums text-[var(--muted)]">
                    {tc.durationMs}ms
                  </span>
                )}
              </div>
              {tc.error && (
                <pre className="ml-5 overflow-x-auto rounded bg-[var(--bg)] p-2 font-mono text-[10.5px] text-[var(--destructive)]">
                  {tc.error}
                </pre>
              )}
            </div>
          ))}
        </div>
      )}
    </div>
  )
})

/* ============================================================================
 * 4. ChatCnPackageInfo (`package-info.json`)
 * ========================================================================== */

export interface PackageInfoSpec {
  name: string
  version: string
  previousVersion?: string
  registry?: string
  license?: string
  breaking?: boolean
  description?: string
}

export const ChatCnPackageInfo = memo(function ChatCnPackageInfo({
  pkg,
  className,
}: {
  pkg: PackageInfoSpec
  className?: string
}) {
  return (
    <div
      data-slot="chatcn-package-info"
      className={cn(
        'my-2.5 flex flex-col gap-2 rounded-[var(--radius)] border border-[var(--border)] bg-[var(--surface)] p-3 text-[12px]',
        className,
      )}
    >
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex items-center gap-2">
          <Package size={14} style={{ color: 'var(--accent)' }} />
          <span className="font-mono font-semibold text-[var(--fg)]">{pkg.name}</span>
          <span className="rounded border border-[var(--border)] bg-[var(--card)] px-1.5 py-px font-mono text-[10.5px] text-[var(--fg)]">
            {pkg.previousVersion ? `${pkg.previousVersion} → ${pkg.version}` : pkg.version}
          </span>
        </div>
        <div className="flex items-center gap-1.5 font-mono text-[10px]">
          {pkg.breaking && (
            <span
              className="rounded px-1.5 py-0.5 font-semibold uppercase"
              style={{
                backgroundColor: 'color-mix(in srgb, var(--destructive) 14%, transparent)',
                color: 'var(--destructive)',
              }}
            >
              Breaking
            </span>
          )}
          {pkg.registry && (
            <span className="rounded border border-[var(--border)] bg-[var(--card)] px-1.5 py-0.5 text-[var(--muted)]">
              {pkg.registry}
            </span>
          )}
          {pkg.license && <span className="text-[var(--muted)]">{pkg.license}</span>}
        </div>
      </div>
      {pkg.description && <p className="text-[11.5px] text-[var(--muted)]">{pkg.description}</p>}
    </div>
  )
})

/* ============================================================================
 * 5. ChatCnSchemaDisplay (`schema-display.json`)
 * ========================================================================== */

export interface SchemaFieldSpec {
  name: string
  type: string
  required?: boolean
  description?: string
}

export interface SchemaDisplaySpec {
  method: string
  path: string
  summary?: string
  fields: readonly SchemaFieldSpec[]
}

export const ChatCnSchemaDisplay = memo(function ChatCnSchemaDisplay({
  schema,
  className,
}: {
  schema: SchemaDisplaySpec
  className?: string
}) {
  const [open, setOpen] = useState(true)
  return (
    <div
      data-slot="chatcn-schema-display"
      className={cn(
        'my-2.5 overflow-hidden rounded-[var(--radius)] border border-[var(--border)] bg-[var(--surface)]',
        className,
      )}
    >
      <button
        type="button"
        onClick={() => setOpen((v) => !v)}
        className="flex w-full cursor-pointer items-center justify-between gap-2 bg-[var(--card)]/70 px-3 py-2 text-left font-mono text-[11.5px]"
      >
        <div className="flex min-w-0 items-center gap-2">
          <Braces size={13} style={{ color: 'var(--accent)' }} />
          <span
            className="rounded px-1.5 py-0.5 text-[10px] font-bold uppercase"
            style={{
              backgroundColor: 'color-mix(in srgb, var(--accent) 14%, transparent)',
              color: 'var(--accent)',
            }}
          >
            {schema.method}
          </span>
          <span className="truncate font-medium text-[var(--fg)]">{schema.path}</span>
        </div>
        <ChevronDown
          size={12.5}
          className={cn('shrink-0 text-[var(--muted)] transition-transform', open && 'rotate-180')}
        />
      </button>
      {open && (
        <div className="flex flex-col gap-2 p-3 text-[11.5px]">
          {schema.summary && <p className="text-[var(--muted)]">{schema.summary}</p>}
          <div className="flex flex-col divide-y divide-[var(--border)]/50 rounded-[var(--radius-sm)] border border-[var(--border)]/70 bg-[var(--bg)]/60">
            {schema.fields.map((f) => (
              <div key={f.name} className="flex flex-wrap items-baseline justify-between gap-2 px-2.5 py-1.5">
                <div className="flex items-center gap-1.5 font-mono">
                  <span className="font-semibold text-[var(--fg)]">{f.name}</span>
                  <span className="text-[10.5px] text-[var(--accent)]">{f.type}</span>
                  {f.required && (
                    <span className="rounded border border-[var(--border)] px-1 text-[9px] uppercase text-[var(--muted)]">
                      req
                    </span>
                  )}
                </div>
                {f.description && <span className="text-[11px] text-[var(--muted)]">{f.description}</span>}
              </div>
            ))}
          </div>
        </div>
      )}
    </div>
  )
})

/* ============================================================================
 * 6. ChatCnDeployStatus (`deploy-status.json`)
 * ========================================================================== */

export interface DeployStatusSpec {
  target: string
  status: 'building' | 'ready' | 'failed'
  url?: string
  branch?: string
  durationLabel?: string
  stages?: readonly { label: string; state: 'done' | 'active' | 'pending' | 'failed' }[]
}

export const ChatCnDeployStatus = memo(function ChatCnDeployStatus({
  deploy,
  className,
}: {
  deploy: DeployStatusSpec
  className?: string
}) {
  const safeUrl = deploy.url ? safeHref(deploy.url) : null
  const stages = deploy.stages ?? [
    { label: 'Build', state: 'done' as const },
    { label: 'Verify', state: deploy.status === 'building' ? ('active' as const) : ('done' as const) },
    {
      label: 'Live',
      state:
        deploy.status === 'ready'
          ? ('done' as const)
          : deploy.status === 'failed'
            ? ('failed' as const)
            : ('pending' as const),
    },
  ]

  return (
    <div
      data-slot="chatcn-deploy-status"
      className={cn(
        'my-2.5 flex flex-col gap-2.5 rounded-[var(--radius)] border border-[var(--border)] bg-[var(--surface)] p-3 text-[12px]',
        className,
      )}
    >
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex items-center gap-2">
          {deploy.status === 'building' ? (
            <Loader2 size={14} className="animate-spin" style={{ color: 'var(--accent)' }} />
          ) : (
            <Rocket
              size={14}
              style={{ color: deploy.status === 'failed' ? 'var(--destructive)' : 'var(--accent)' }}
            />
          )}
          <span className="font-semibold text-[var(--fg)]">{deploy.target}</span>
          {deploy.branch && (
            <span className="font-mono text-[10.5px] text-[var(--muted)]">({deploy.branch})</span>
          )}
        </div>
        <div className="flex items-center gap-2 font-mono text-[10.5px]">
          {deploy.durationLabel && (
            <span className="inline-flex items-center gap-1 text-[var(--muted)]">
              <Clock size={10} />
              {deploy.durationLabel}
            </span>
          )}
          <span
            className="rounded-full border border-[var(--border)] bg-[var(--card)] px-2 py-0.5 uppercase"
            style={{
              color: deploy.status === 'failed' ? 'var(--destructive)' : 'var(--accent)',
            }}
          >
            {deploy.status}
          </span>
        </div>
      </div>

      <div className="grid grid-cols-3 gap-1.5">
        {stages.map((st) => (
          <div
            key={st.label}
            className="flex items-center justify-between rounded-[var(--radius-sm)] border border-[var(--border)]/75 bg-[var(--card)]/65 px-2.5 py-1.5 font-mono text-[10.5px]"
          >
            <span className="text-[var(--fg)]">{st.label}</span>
            <span
              style={{
                color:
                  st.state === 'failed'
                    ? 'var(--destructive)'
                    : st.state === 'done' || st.state === 'active'
                      ? 'var(--accent)'
                      : 'var(--muted)',
              }}
            >
              {st.state === 'done' ? '✓' : st.state === 'active' ? '…' : st.state === 'failed' ? '✕' : '○'}
            </span>
          </div>
        ))}
      </div>

      {safeUrl && (
        <a
          href={safeUrl}
          target="_blank"
          rel="noreferrer"
          className="inline-flex items-center gap-1 font-mono text-[11px] text-[var(--accent)] hover:underline"
        >
          <span className="truncate">{deploy.url}</span>
          <ExternalLink size={10.5} />
        </a>
      )}
    </div>
  )
})

/* ============================================================================
 * 7. ChatCnSourceDocument (`source-document.json`) & ChatCnDocumentViewer (`document-viewer.json`)
 * ========================================================================== */

export interface SourceDocumentItem {
  id: string
  title: string
  url?: string
  domain?: string
  page?: string
  excerpt?: string
}

export const ChatCnDocumentViewer = memo(function ChatCnDocumentViewer({
  doc,
  onClose,
  className,
}: {
  doc: SourceDocumentItem
  onClose?: () => void
  className?: string
}) {
  const [copied, setCopied] = useState(false)
  const href = doc.url ? safeHref(doc.url) : null

  return (
    <div
      data-slot="chatcn-document-viewer"
      className={cn(
        'overflow-hidden rounded-[var(--radius)] border border-[var(--border)] bg-[var(--surface)]',
        className,
      )}
    >
      <div className="flex items-center justify-between gap-2 border-b border-[var(--border)] bg-[var(--card)]/70 px-3 py-2">
        <div className="flex min-w-0 items-center gap-2">
          <BookOpen size={13} style={{ color: 'var(--accent)' }} />
          <span className="truncate text-[12px] font-semibold text-[var(--fg)]">{doc.title}</span>
          {doc.page && (
            <span className="shrink-0 rounded border border-[var(--border)] bg-[var(--bg)] px-1.5 py-px font-mono text-[9.5px] text-[var(--muted)]">
              {doc.page}
            </span>
          )}
        </div>
        <div className="flex shrink-0 items-center gap-1">
          {doc.excerpt && (
            <button
              type="button"
              onClick={() => {
                if (navigator.clipboard?.writeText) void navigator.clipboard.writeText(doc.excerpt || '')
                setCopied(true)
                window.setTimeout(() => setCopied(false), 1200)
              }}
              className="cursor-pointer rounded p-1 text-[var(--muted)] hover:bg-[var(--bg)] hover:text-[var(--fg)]"
              title="Copy excerpt"
            >
              {copied ? <Check size={11.5} style={{ color: 'var(--accent)' }} /> : <Copy size={11.5} />}
            </button>
          )}
          {href && (
            <a
              href={href}
              target="_blank"
              rel="noreferrer"
              className="rounded p-1 text-[var(--muted)] hover:bg-[var(--bg)] hover:text-[var(--accent)]"
              title="Open source"
            >
              <ExternalLink size={11.5} />
            </a>
          )}
          {onClose && (
            <button
              type="button"
              onClick={onClose}
              className="cursor-pointer rounded px-1.5 py-0.5 font-mono text-[10px] text-[var(--muted)] hover:text-[var(--fg)]"
            >
              Close
            </button>
          )}
        </div>
      </div>
      <div className="max-h-56 overflow-y-auto p-3 text-[12px] leading-relaxed text-[var(--fg)]/88">
        {doc.excerpt || 'Source referenced during this turn. Click the external link icon to inspect the full page.'}
      </div>
    </div>
  )
})

export const ChatCnSourceDocument = memo(function ChatCnSourceDocument({
  sources,
  className,
}: {
  sources: readonly SourceDocumentItem[]
  className?: string
}) {
  const [activeId, setActiveId] = useState<string | null>(null)
  if (sources.length === 0) return null
  const activeDoc = sources.find((s) => s.id === activeId) || null

  return (
    <div data-slot="chatcn-source-document" className={cn('flex flex-col gap-2', className)}>
      <div className="flex flex-wrap items-center gap-1.5">
        {sources.map((src, i) => {
          const selected = src.id === activeId
          return (
            <button
              key={src.id}
              type="button"
              onClick={() => setActiveId(selected ? null : src.id)}
              className={cn(
                'inline-flex max-w-[240px] cursor-pointer items-center gap-1.5 rounded-full border px-2.5 py-1 text-[11px] transition-colors',
                selected
                  ? 'border-[var(--accent)]/60 bg-[color-mix(in_srgb,var(--accent)_12%,var(--card))] text-[var(--fg)]'
                  : 'border-[var(--border)] bg-[var(--surface)] text-[var(--muted)] hover:border-[var(--muted)]/60 hover:text-[var(--fg)]',
              )}
            >
              <FileText size={11} style={{ color: selected ? 'var(--accent)' : 'var(--muted)' }} />
              <span className="font-mono text-[9.5px] text-[var(--accent)]">[{i + 1}]</span>
              <span className="truncate">{src.domain || src.title}</span>
            </button>
          )
        })}
      </div>
      {activeDoc && <ChatCnDocumentViewer doc={activeDoc} onClose={() => setActiveId(null)} />}
    </div>
  )
})

/* ============================================================================
 * 8. ChatCnGenUi (`chatcn-genui.json`) — Dynamic Generative UI Card Dispatcher
 * ========================================================================== */

export const ChatCnGenUi = memo(function ChatCnGenUi({
  spec,
  className,
}: {
  spec: Record<string, unknown>
  className?: string
}) {
  const type = String(spec.type || spec.kind || 'card').toLowerCase()

  if (type === 'commit' && typeof spec.sha === 'string') {
    return <ChatCnCommitCard commit={spec as unknown as CommitCardSpec} className={className} />
  }
  if (type === 'test_results' || type === 'tests') {
    const report: TestSuiteSpec = {
      suite: String(spec.suite || spec.title || 'Test Suite'),
      passed: Number(spec.passed ?? 0),
      failed: Number(spec.failed ?? 0),
      skipped: spec.skipped !== undefined ? Number(spec.skipped) : undefined,
      durationLabel: typeof spec.duration === 'string' ? spec.duration : undefined,
      cases: Array.isArray(spec.cases) ? (spec.cases as TestCaseItem[]) : [],
    }
    return <ChatCnTestResults report={report} className={className} />
  }
  if (type === 'package' && typeof spec.name === 'string') {
    return <ChatCnPackageInfo pkg={spec as unknown as PackageInfoSpec} className={className} />
  }
  if (type === 'schema' && typeof spec.path === 'string') {
    return <ChatCnSchemaDisplay schema={spec as unknown as SchemaDisplaySpec} className={className} />
  }
  if (type === 'deploy' && typeof spec.target === 'string') {
    return <ChatCnDeployStatus deploy={spec as unknown as DeployStatusSpec} className={className} />
  }
  if (type === 'document' && typeof spec.title === 'string') {
    return (
      <ChatCnDocumentViewer
        doc={{
          id: String(spec.id || 'doc'),
          title: String(spec.title),
          url: typeof spec.url === 'string' ? spec.url : undefined,
          page: typeof spec.page === 'string' ? spec.page : undefined,
          excerpt: typeof spec.excerpt === 'string' ? spec.excerpt : typeof spec.content === 'string' ? spec.content : undefined,
        }}
        className={className}
      />
    )
  }

  // Metrics / key-value / generic GenUI surface
  const title = typeof spec.title === 'string' ? spec.title : 'Interactive View'
  const subtitle = typeof spec.subtitle === 'string' ? spec.subtitle : undefined
  const metrics = Array.isArray(spec.metrics)
    ? (spec.metrics as Array<{ label: string; value: string; delta?: string }>)
    : null

  return (
    <div
      data-slot="chatcn-genui"
      className={cn(
        'my-2.5 flex flex-col gap-2.5 rounded-[var(--radius)] border border-[var(--border)] bg-[var(--surface)] p-3.5',
        className,
      )}
    >
      <div className="flex items-center justify-between gap-2">
        <div className="flex items-center gap-1.5">
          <Sparkles size={13} style={{ color: 'var(--accent)' }} />
          <span className="text-[12.5px] font-semibold text-[var(--fg)]">{title}</span>
        </div>
        <span className="rounded border border-[var(--border)] bg-[var(--card)] px-1.5 py-px font-mono text-[9.5px] uppercase text-[var(--muted)]">
          GenUI
        </span>
      </div>
      {subtitle && <p className="text-[11.5px] text-[var(--muted)]">{subtitle}</p>}
      {metrics ? (
        <div className="grid grid-cols-2 gap-2 sm:grid-cols-3">
          {metrics.map((m, i) => (
            <div
              key={i}
              className="rounded-[var(--radius-sm)] border border-[var(--border)]/75 bg-[var(--card)]/70 px-2.5 py-2"
            >
              <div className="font-mono text-[10px] uppercase tracking-wider text-[var(--muted)]">
                {m.label}
              </div>
              <div className="mt-0.5 flex items-baseline gap-1.5">
                <span className="font-mono text-[15px] font-semibold tabular-nums text-[var(--fg)]">
                  {m.value}
                </span>
                {m.delta && (
                  <span className="font-mono text-[10px]" style={{ color: 'var(--accent)' }}>
                    {m.delta}
                  </span>
                )}
              </div>
            </div>
          ))}
        </div>
      ) : (
        <ChatCnJsonViewer data={spec} title={title} className="my-0" />
      )}
    </div>
  )
})
