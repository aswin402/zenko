'use client'

/**
 * Official shadcn/ui AI Elements (`elements.ai-sdk.dev`) — File Tree, Test Results,
 * Stack Trace, Snippet, Artifact, Schema Display, Environment Variables, and
 * Package Info — strictly bound to Zenko's 60/30/10 theme tokens.
 */
import { memo, useState, type ReactNode } from 'react'
import {
  AlertTriangle,
  Check,
  CheckCircle2,
  ChevronDown,
  ChevronRight,
  CircleX,
  Copy,
  Eye,
  EyeOff,
  FileCode2,
  Folder,
  FolderOpen,
  Layers,
} from 'lucide-react'
import { cn } from '@/lib/utils'

/* ── 1. AI Elements File Tree (`ai-elements/file-tree.tsx`) ──────────────── */

export interface AiElementsFileNode {
  path: string
  name: string
  kind: 'folder' | 'file'
  badge?: string
  children?: readonly AiElementsFileNode[]
}

function FileTreeBranch({
  node,
  depth,
  selected,
  onSelect,
}: {
  node: AiElementsFileNode
  depth: number
  selected: string
  onSelect: (path: string) => void
}) {
  const [open, setOpen] = useState(depth < 2)
  const isSel = selected === node.path

  if (node.kind === 'folder') {
    return (
      <div>
        <button
          type="button"
          onClick={() => setOpen((o) => !o)}
          style={{ paddingLeft: `${depth * 14 + 8}px` }}
          className="flex w-full cursor-pointer items-center gap-1.5 rounded-md py-1 pr-2 text-left text-[12px] text-[var(--fg)]/90 transition-colors hover:bg-[var(--card)]"
        >
          <ChevronRight className={cn('size-3 text-[var(--muted)] transition-transform', open && 'rotate-90')} />
          {open ? (
            <FolderOpen className="size-3.5 text-[var(--accent)]" />
          ) : (
            <Folder className="size-3.5 text-[var(--muted)]" />
          )}
          <span className="truncate font-mono">{node.name}</span>
        </button>
        {open && node.children ? (
          <div>
            {node.children.map((child) => (
              <FileTreeBranch
                key={child.path}
                node={child}
                depth={depth + 1}
                selected={selected}
                onSelect={onSelect}
              />
            ))}
          </div>
        ) : null}
      </div>
    )
  }

  return (
    <button
      type="button"
      onClick={() => onSelect(node.path)}
      style={{ paddingLeft: `${depth * 14 + 22}px` }}
      className={cn(
        'flex w-full cursor-pointer items-center justify-between gap-2 rounded-md py-1 pr-2 text-left text-[12px] transition-colors',
        isSel
          ? 'bg-[var(--card)] font-medium text-[var(--fg)]'
          : 'text-[var(--muted)] hover:bg-[var(--card)]/60 hover:text-[var(--fg)]',
      )}
    >
      <span className="flex min-w-0 items-center gap-1.5">
        <FileCode2 className="size-3.5 shrink-0 text-[var(--muted)]" />
        <span className="truncate font-mono">{node.name}</span>
      </span>
      {node.badge ? (
        <span className="shrink-0 font-mono text-[10px] text-[var(--accent)]">{node.badge}</span>
      ) : null}
    </button>
  )
}

export const AiElementsFileTree = memo(function AiElementsFileTree({
  nodes,
  defaultSelected = '',
  className,
}: {
  nodes: readonly AiElementsFileNode[]
  defaultSelected?: string
  className?: string
}) {
  const [selected, setSelected] = useState(defaultSelected)
  return (
    <div
      data-slot="ai-elements-file-tree"
      className={cn(
        'rounded-lg border border-[var(--border)] bg-[var(--surface)]/80 p-2 font-mono text-xs',
        className,
      )}
    >
      {nodes.map((node) => (
        <FileTreeBranch
          key={node.path}
          node={node}
          depth={0}
          selected={selected}
          onSelect={setSelected}
        />
      ))}
    </div>
  )
})

/* ── 2. AI Elements Test Results (`ai-elements/test-results.tsx`) ────────── */

export const AiElementsTestResults = memo(function AiElementsTestResults({
  title = 'Test Results',
  passed,
  failed,
  skipped = 0,
  durationMs,
  cases,
  className,
}: {
  title?: string
  passed: number
  failed: number
  skipped?: number
  durationMs?: number
  cases: ReadonlyArray<{ id: string; name: string; status: 'passed' | 'failed' | 'skipped'; durationMs?: number }>
  className?: string
}) {
  const total = Math.max(1, passed + failed + skipped)
  const pct = Math.round((passed / total) * 100)

  return (
    <div
      data-slot="ai-elements-test-results"
      className={cn(
        'overflow-hidden rounded-xl border border-[var(--border)] bg-[var(--surface)]/80 text-xs',
        className,
      )}
    >
      <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border)]/70 px-3.5 py-2.5">
        <span className="text-[13px] font-semibold text-[var(--fg)]">{title}</span>
        <div className="flex items-center gap-1.5 font-mono text-[11px]">
          <span className="rounded-md bg-[var(--success)]/12 px-2 py-0.5 text-[var(--success)]">
            {passed} passed
          </span>
          {failed > 0 ? (
            <span className="rounded-md bg-[var(--destructive)]/12 px-2 py-0.5 text-[var(--destructive)]">
              {failed} failed
            </span>
          ) : null}
          {durationMs ? <span className="text-[var(--muted)]">{durationMs}ms</span> : null}
        </div>
      </div>

      <div className="border-b border-[var(--border)]/60 px-3.5 py-2">
        <div className="mb-1 flex justify-between font-mono text-[10.5px] text-[var(--muted)]">
          <span>
            {passed}/{total} passed
          </span>
          <span>{pct}%</span>
        </div>
        <div className="h-1.5 w-full overflow-hidden rounded-full bg-[var(--border)]">
          <div className="h-full rounded-full bg-[var(--accent)]" style={{ width: `${pct}%` }} />
        </div>
      </div>

      <div className="divide-y divide-[var(--border)]/50">
        {cases.map((tc) => (
          <div key={tc.id} className="flex items-center justify-between gap-2 px-3.5 py-2">
            <span className="flex min-w-0 items-center gap-2">
              {tc.status === 'passed' ? (
                <CheckCircle2 className="size-3.5 shrink-0 text-[var(--success)]" />
              ) : (
                <CircleX className="size-3.5 shrink-0 text-[var(--destructive)]" />
              )}
              <span className="truncate font-mono text-[11.5px] text-[var(--fg)]/90">{tc.name}</span>
            </span>
            {tc.durationMs !== undefined ? (
              <span className="shrink-0 font-mono text-[10.5px] text-[var(--muted)]">
                {tc.durationMs}ms
              </span>
            ) : null}
          </div>
        ))}
      </div>
    </div>
  )
})

/* ── 3. AI Elements Stack Trace (`ai-elements/stack-trace.tsx`) ──────────── */

export const AiElementsStackTrace = memo(function AiElementsStackTrace({
  errorType,
  message,
  frames,
  defaultOpen = true,
  className,
}: {
  errorType: string
  message: string
  frames: ReadonlyArray<{ fn: string; file: string; internal?: boolean }>
  defaultOpen?: boolean
  className?: string
}) {
  const [open, setOpen] = useState(defaultOpen)
  const [copied, setCopied] = useState(false)

  return (
    <div
      data-slot="ai-elements-stack-trace"
      className={cn(
        'overflow-hidden rounded-xl border border-[var(--border)] bg-[var(--surface)]/80 font-mono text-xs',
        className,
      )}
    >
      <div className="flex items-center justify-between gap-2 bg-[var(--destructive)]/8 px-3.5 py-2.5">
        <button
          type="button"
          onClick={() => setOpen((o) => !o)}
          className="flex min-w-0 flex-1 cursor-pointer items-center gap-2 text-left"
        >
          <AlertTriangle className="size-3.5 shrink-0 text-[var(--destructive)]" />
          <span className="font-semibold text-[var(--destructive)]">{errorType}:</span>
          <span className="truncate text-[var(--fg)]">{message}</span>
          <ChevronDown className={cn('ml-auto size-3.5 shrink-0 text-[var(--muted)] transition-transform', open && 'rotate-180')} />
        </button>
        <button
          type="button"
          aria-label="Copy stack trace"
          onClick={() => {
            const raw = `${errorType}: ${message}\n${frames.map((f) => `  at ${f.fn} (${f.file})`).join('\n')}`
            navigator.clipboard?.writeText(raw).catch(() => {})
            setCopied(true)
            window.setTimeout(() => setCopied(false), 1200)
          }}
          className="cursor-pointer rounded p-1 text-[var(--muted)] hover:bg-[var(--card)] hover:text-[var(--fg)]"
        >
          {copied ? <Check className="size-3.5 text-[var(--success)]" /> : <Copy className="size-3.5" />}
        </button>
      </div>
      {open ? (
        <div className="divide-y divide-[var(--border)]/45 border-t border-[var(--border)]/70">
          {frames.map((frame, i) => (
            <div
              key={`${frame.fn}-${i}`}
              className={cn(
                'flex items-center justify-between gap-3 px-3.5 py-1.5 text-[11.5px]',
                frame.internal ? 'text-[var(--muted)]/60' : 'text-[var(--fg)]/90',
              )}
            >
              <span className="truncate">at {frame.fn}</span>
              <span className="shrink-0 text-[var(--accent)]">{frame.file}</span>
            </div>
          ))}
        </div>
      ) : null}
    </div>
  )
})

/* ── 4. AI Elements Snippet (`ai-elements/snippet.tsx`) ──────────────────── */

export const AiElementsSnippet = memo(function AiElementsSnippet({
  prefix = '$',
  code,
  className,
}: {
  prefix?: string
  code: string
  className?: string
}) {
  const [copied, setCopied] = useState(false)
  const isMultiLine = code.includes('\n')
  return (
    <div
      data-slot="ai-elements-snippet"
      className={cn(
        'flex w-full gap-2 rounded-lg border border-[var(--border)] bg-[var(--surface)]/85 px-3 py-2 font-mono text-[12px]',
        isMultiLine ? 'items-start' : 'items-center',
        className,
      )}
    >
      <span className="select-none text-[var(--accent)]">{prefix}</span>
      <code
        className={cn(
          'min-w-0 flex-1 text-[var(--fg)]',
          isMultiLine ? 'overflow-x-auto whitespace-pre leading-relaxed' : 'truncate',
        )}
      >
        {code}
      </code>
      <button
        type="button"
        aria-label="Copy snippet"
        onClick={() => {
          navigator.clipboard?.writeText(code).catch(() => {})
          setCopied(true)
          window.setTimeout(() => setCopied(false), 1200)
        }}
        className="inline-flex size-6 shrink-0 cursor-pointer items-center justify-center rounded-md text-[var(--muted)] transition-colors hover:bg-[var(--card)] hover:text-[var(--fg)]"
      >
        {copied ? <Check className="size-3.5 text-[var(--success)]" /> : <Copy className="size-3.5" />}
      </button>
    </div>
  )
})

/* ── 5. AI Elements Artifact (`ai-elements/artifact.tsx`) ────────────────── */

export const AiElementsArtifact = memo(function AiElementsArtifact({
  title,
  description,
  actions,
  children,
  className,
}: {
  title: string
  description?: string
  actions?: ReactNode
  children: ReactNode
  className?: string
}) {
  return (
    <div
      data-slot="ai-elements-artifact"
      className={cn(
        'flex flex-col overflow-hidden rounded-xl border border-[var(--border)] bg-[var(--surface)]/85 shadow-xs',
        className,
      )}
    >
      <div className="flex items-center justify-between gap-3 border-b border-[var(--border)]/70 bg-[var(--card)]/65 px-4 py-2.5">
        <div className="min-w-0">
          <div className="truncate text-[13px] font-medium text-[var(--fg)]">{title}</div>
          {description ? (
            <div className="truncate text-[11px] text-[var(--muted)]">{description}</div>
          ) : null}
        </div>
        {actions ? <div className="flex shrink-0 items-center gap-1">{actions}</div> : null}
      </div>
      <div className="p-4 text-[12.5px]">{children}</div>
    </div>
  )
})

/* ── 6. AI Elements Schema / Env / Package Inspectors ────────────────────── */

export const AiElementsSchemaDisplay = memo(function AiElementsSchemaDisplay({
  method = 'POST',
  path,
  fields,
  className,
}: {
  method?: 'GET' | 'POST' | 'PUT' | 'PATCH' | 'DELETE'
  path: string
  fields: ReadonlyArray<{ name: string; type: string; required?: boolean; description?: string }>
  className?: string
}) {
  return (
    <div
      data-slot="ai-elements-schema"
      className={cn(
        'overflow-hidden rounded-xl border border-[var(--border)] bg-[var(--surface)]/80 font-mono text-xs',
        className,
      )}
    >
      <div className="flex items-center gap-2 border-b border-[var(--border)]/70 px-3.5 py-2.5">
        <span className="rounded bg-[var(--accent)]/15 px-1.5 py-0.5 text-[10.5px] font-semibold text-[var(--accent)]">
          {method}
        </span>
        <span className="truncate text-[var(--fg)]">{path}</span>
      </div>
      <div className="divide-y divide-[var(--border)]/50">
        {fields.map((f) => (
          <div key={f.name} className="flex flex-col gap-0.5 px-3.5 py-2">
            <div className="flex items-center gap-2">
              <span className="font-medium text-[var(--fg)]">{f.name}</span>
              <span className="rounded bg-[var(--card)] px-1.5 py-px text-[10.5px] text-[var(--muted)]">
                {f.type}
              </span>
              {f.required ? (
                <span className="text-[10px] text-[var(--accent)]">required</span>
              ) : null}
            </div>
            {f.description ? (
              <span className="font-sans text-[11.5px] text-[var(--muted)]">{f.description}</span>
            ) : null}
          </div>
        ))}
      </div>
    </div>
  )
})

export const AiElementsEnvironmentVariables = memo(function AiElementsEnvironmentVariables({
  variables,
  className,
}: {
  variables: ReadonlyArray<{ key: string; value: string; secret?: boolean }>
  className?: string
}) {
  const [reveal, setReveal] = useState(false)
  return (
    <div
      data-slot="ai-elements-env"
      className={cn(
        'overflow-hidden rounded-xl border border-[var(--border)] bg-[var(--surface)]/80 font-mono text-xs',
        className,
      )}
    >
      <div className="flex items-center justify-between border-b border-[var(--border)]/70 px-3.5 py-2">
        <span className="font-sans text-[12.5px] font-medium text-[var(--fg)]">
          Environment Variables
        </span>
        <button
          type="button"
          onClick={() => setReveal((r) => !r)}
          className="inline-flex cursor-pointer items-center gap-1 rounded px-2 py-0.5 font-sans text-[11px] text-[var(--muted)] hover:bg-[var(--card)] hover:text-[var(--fg)]"
        >
          {reveal ? <EyeOff className="size-3" /> : <Eye className="size-3" />}
          <span>{reveal ? 'Mask' : 'Reveal'}</span>
        </button>
      </div>
      <div className="divide-y divide-[var(--border)]/50">
        {variables.map((v) => (
          <div key={v.key} className="flex items-center justify-between gap-3 px-3.5 py-2">
            <span className="text-[var(--fg)]/90">{v.key}</span>
            <span className="truncate text-[var(--muted)]">
              {v.secret && !reveal ? '••••••••••••' : v.value}
            </span>
          </div>
        ))}
      </div>
    </div>
  )
})

export const AiElementsPackageInfo = memo(function AiElementsPackageInfo({
  name,
  currentVersion,
  newVersion,
  description,
  className,
}: {
  name: string
  currentVersion: string
  newVersion: string
  description?: string
  className?: string
}) {
  return (
    <div
      data-slot="ai-elements-package"
      className={cn(
        'rounded-xl border border-[var(--border)] bg-[var(--surface)]/80 p-3.5 text-xs',
        className,
      )}
    >
      <div className="flex items-center justify-between gap-2">
        <span className="inline-flex items-center gap-2 font-mono text-[13px] font-semibold text-[var(--fg)]">
          <Layers className="size-3.5 text-[var(--accent)]" />
          {name}
        </span>
        <span className="rounded-md border border-[var(--border)] bg-[var(--card)] px-2 py-0.5 font-mono text-[11px] text-[var(--accent)]">
          {currentVersion} → {newVersion}
        </span>
      </div>
      {description ? <p className="mt-1.5 text-[12px] text-[var(--muted)]">{description}</p> : null}
    </div>
  )
})
