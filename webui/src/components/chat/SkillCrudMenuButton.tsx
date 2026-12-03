import { useCallback, useEffect, useMemo, useState } from 'react'
import {
  BookOpen,
  Check,
  FileCode2,
  RotateCcw,
  Sliders,
  Trash2,
  X,
} from 'lucide-react'
import { api } from '@/lib/api'
import { Popover, PopoverContent, PopoverTrigger } from '@/components/motion/popover'
import { CompactScrollArea } from '@/components/ui/CompactScrollArea'
import { ZenkoTooltip } from '@/components/ui/Tooltip'
import { cn } from '@/lib/utils'
import type { SkillCrudOperation, SkillDoc } from '@/lib/types'

const SKILL_CRUD_ACTION_LABEL: Record<string, string> = {
  create: 'Created',
  patch: 'Patched',
  write_subfile: 'Subfile',
  remove_subfile: 'Removed file',
  toggle: 'Toggled',
  rollback: 'Rolled back',
  delete: 'Deleted',
  approve: 'Approved',
}

interface LiveSkillState {
  status: 'active' | 'draft' | 'deleted'
  enabled: boolean
  content?: string
  description?: string
  triggers?: string[]
  allowed_tools?: string[]
  source?: 'builtin' | 'global' | 'workspace'
}

/**
 * Minimal, theme-native Skill CRUD badge & review popover rendered at the end of assistant
 * messages (beside CheckpointMenuButton) whenever a turn creates, patches, toggles, rolls back,
 * or deletes a procedural skill. Strictly inherits 60/30/10 theme tokens.
 */
export function SkillCrudMenuButton({
  sessionId,
  operations,
  popoverStyle = 'gooey',
  minimalTrigger = false,
  skillVersion = 0,
  onNotify,
}: {
  sessionId: string | null
  operations: SkillCrudOperation[]
  popoverStyle?: 'gooey' | 'crisp'
  minimalTrigger?: boolean
  skillVersion?: number
  onNotify?: (message: string, tone: 'success' | 'error' | 'info') => void
}) {
  const [open, setOpen] = useState(false)
  const [expandedIdx, setExpandedIdx] = useState<number | null>(null)
  const [liveBySlug, setLiveBySlug] = useState<Record<string, LiveSkillState>>({})
  const [busyKey, setBusyKey] = useState<string | null>(null)

  useEffect(() => {
    setOpen(false)
    setExpandedIdx(null)
  }, [sessionId])

  const syncLiveSkills = useCallback(async () => {
    try {
      const list = await api<SkillDoc[]>('/api/skills')
      const next: Record<string, LiveSkillState> = {}
      const seen = new Set<string>()
      for (const sk of list) {
        const key = sk.slug.toLowerCase()
        seen.add(key)
        next[key] = {
          status: sk.status === 'draft' ? 'draft' : 'active',
          enabled: sk.enabled,
          content: sk.content,
          description: sk.description,
          triggers: sk.triggers,
          allowed_tools: sk.allowed_tools,
          source: sk.source,
        }
      }
      for (const op of operations) {
        const key = op.slug.toLowerCase()
        if (!seen.has(key)) {
          next[key] = { status: 'deleted', enabled: false, source: op.source }
        }
      }
      setLiveBySlug(next)
    } catch {
      // Keep snapshot state from turn event if daemon is temporarily unreachable.
    }
  }, [operations])

  useEffect(() => {
    if (open || skillVersion > 0) {
      void syncLiveSkills()
    }
  }, [open, skillVersion, syncLiveSkills])

  const resolvedOps = useMemo(() => {
    return operations.map((op) => {
      const live = liveBySlug[op.slug.toLowerCase()]
      const status = live?.status ?? op.status
      const enabled = live?.enabled ?? op.enabled
      const source = live?.source ?? op.source ?? 'global'
      return {
        op,
        live,
        status,
        enabled,
        source,
      }
    })
  }, [operations, liveBySlug])

  if (resolvedOps.length === 0) {
    return null
  }

  const draftCount = resolvedOps.filter((r) => r.status === 'draft').length
  const uniqueSlugs = new Set(resolvedOps.map((r) => r.op.slug.toLowerCase())).size
  const tooltipLabel =
    draftCount > 0
      ? `Skill changes (${resolvedOps.length} · ${draftCount} draft awaiting approval)`
      : `Skill changes (${resolvedOps.length} op${resolvedOps.length === 1 ? '' : 's'} across ${uniqueSlugs} skill${uniqueSlugs === 1 ? '' : 's'})`

  const handleApprove = async (slug: string) => {
    const key = `approve:${slug}`
    setBusyKey(key)
    try {
      await api(`/api/skills/${encodeURIComponent(slug)}/approve`, { method: 'POST' })
      setLiveBySlug((prev) => ({
        ...prev,
        [slug.toLowerCase()]: {
          ...prev[slug.toLowerCase()],
          status: 'active',
          enabled: true,
        },
      }))
      onNotify?.(`Approved skill ${slug}`, 'success')
      void syncLiveSkills()
    } catch (e: unknown) {
      onNotify?.(e instanceof Error ? e.message : 'Failed to approve skill', 'error')
    } finally {
      setBusyKey(null)
    }
  }

  const handleToggle = async (slug: string, nextEnabled: boolean) => {
    const key = `toggle:${slug}`
    setBusyKey(key)
    try {
      await api(`/api/skills/${encodeURIComponent(slug)}/toggle`, {
        method: 'POST',
        body: JSON.stringify({ enabled: nextEnabled }),
      })
      setLiveBySlug((prev) => ({
        ...prev,
        [slug.toLowerCase()]: {
          ...prev[slug.toLowerCase()],
          status: 'active',
          enabled: nextEnabled,
        },
      }))
      onNotify?.(`${nextEnabled ? 'Enabled' : 'Disabled'} skill ${slug}`, 'info')
      void syncLiveSkills()
    } catch (e: unknown) {
      onNotify?.(e instanceof Error ? e.message : 'Failed to toggle skill', 'error')
    } finally {
      setBusyKey(null)
    }
  }

  const handleRollback = async (slug: string, snapshotId: string) => {
    const key = `rollback:${snapshotId}`
    setBusyKey(key)
    try {
      await api('/api/skills/rollback', {
        method: 'POST',
        body: JSON.stringify({ snapshot_id: snapshotId }),
      })
      onNotify?.(`Rolled back skill ${slug}`, 'success')
      void syncLiveSkills()
    } catch (e: unknown) {
      onNotify?.(e instanceof Error ? e.message : 'Rollback failed', 'error')
    } finally {
      setBusyKey(null)
    }
  }

  const handleDelete = async (slug: string) => {
    const key = `delete:${slug}`
    setBusyKey(key)
    try {
      await api(`/api/skills/${encodeURIComponent(slug)}`, { method: 'DELETE' })
      setLiveBySlug((prev) => ({
        ...prev,
        [slug.toLowerCase()]: {
          ...prev[slug.toLowerCase()],
          status: 'deleted',
          enabled: false,
        },
      }))
      onNotify?.(`Deleted skill ${slug}`, 'info')
      void syncLiveSkills()
    } catch (e: unknown) {
      onNotify?.(e instanceof Error ? e.message : 'Delete failed', 'error')
    } finally {
      setBusyKey(null)
    }
  }

  return (
    <ZenkoTooltip label={tooltipLabel} side="top" disabled={open}>
      <Popover
        open={open}
        onOpenChange={(next) => {
          setOpen(next)
          if (!next) setExpandedIdx(null)
        }}
        side="top"
        align="start"
        sideOffset={8}
        panelRadius={12}
        gooStrength={popoverStyle === 'gooey' ? 6 : 0}
      >
        <PopoverTrigger>
          <button
            type="button"
            aria-label={tooltipLabel}
            aria-expanded={open}
            className={cn(
              minimalTrigger
                ? 'inline-flex cursor-pointer items-center gap-1 text-[11.5px] text-[var(--muted)]/80 transition-colors hover:text-[var(--fg)]'
                : 'inline-flex h-7 cursor-pointer items-center justify-center gap-1.5 rounded-md border px-2 text-[11px] outline-none transition-colors focus-visible:ring-2 focus-visible:ring-ring',
              !minimalTrigger &&
                (draftCount > 0 || open
                  ? 'border-[var(--accent)]/45 bg-[var(--surface)] text-[var(--accent)]'
                  : 'border-[var(--border)]/80 bg-[var(--surface)]/70 text-[var(--muted)] hover:border-[var(--border)] hover:text-[var(--fg)]'),
            )}
          >
            <BookOpen className="size-3.5 shrink-0" />
            <span className="font-mono text-[10.5px] tabular-nums">
              {draftCount > 0 ? `${draftCount} draft` : `Skills · ${resolvedOps.length}`}
            </span>
          </button>
        </PopoverTrigger>

        <PopoverContent className="w-[392px] max-w-[92vw] rounded-[12px] border border-[var(--border)] bg-[var(--surface)] p-2.5 shadow-2xl">
          {/* Header */}
          <div className="mb-2 flex items-center justify-between gap-2">
            <div className="flex items-center gap-1.5">
              <BookOpen size={12.5} style={{ color: 'var(--accent)' }} />
              <span className="text-[12px] font-medium text-[var(--fg)]">Skill Changes</span>
              <span className="rounded-full border border-[var(--border)] bg-[var(--bg)] px-1.5 py-px font-mono text-[9.5px] tabular-nums text-[var(--muted)]">
                {resolvedOps.length}
              </span>
              {draftCount > 0 && (
                <span className="rounded-full border border-[var(--accent)]/45 bg-[var(--bg)] px-1.5 py-px font-mono text-[9.5px] tabular-nums text-[var(--accent)]">
                  {draftCount} draft
                </span>
              )}
            </div>
            <button
              type="button"
              aria-label="Close skill changes"
              onClick={() => setOpen(false)}
              className="grid size-6 cursor-pointer place-items-center rounded-md text-[var(--muted)] transition-colors hover:bg-[var(--card)] hover:text-[var(--fg)]"
            >
              <X size={12} />
            </button>
          </div>

          {/* Per-operation list */}
          <CompactScrollArea autoHeight viewportClassName="max-h-72 pr-2">
            <div className="flex flex-col gap-1.5">
              {resolvedOps.map(({ op, live, status, enabled, source }, idx) => {
                const isExpanded = expandedIdx === idx
                const isDraft = status === 'draft'
                const isDeleted = status === 'deleted'
                const actionLabel = SKILL_CRUD_ACTION_LABEL[op.action] || op.action
                const stateLabel = isDeleted
                  ? 'deleted'
                  : isDraft
                    ? 'draft'
                    : enabled
                      ? 'active'
                      : 'disabled'
                const hasPreview = Boolean(
                  op.diff || live?.content || (op.lint_warnings && op.lint_warnings.length > 0),
                )
                const busy = busyKey !== null

                return (
                  <div
                    key={`${op.slug}-${op.action}-${idx}`}
                    className={cn(
                      'rounded-lg border bg-[var(--bg)]/85 px-2.5 py-2 transition-colors',
                      isDraft
                        ? 'border-[var(--accent)]/40'
                        : 'border-[var(--border)]/70 hover:border-[var(--border)]',
                    )}
                  >
                    <div className="flex items-start justify-between gap-2 text-[11px]">
                      <button
                        type="button"
                        onClick={() => setExpandedIdx(isExpanded ? null : idx)}
                        className="min-w-0 flex-1 cursor-pointer text-left"
                      >
                        <div className="flex flex-wrap items-center gap-1.5">
                          <span className="truncate font-mono font-medium text-[var(--fg)]">
                            {op.slug}
                          </span>
                          <span className="font-mono text-[9.5px] text-[var(--muted)]">
                            {actionLabel}
                          </span>
                          <span
                            className={cn(
                              'rounded border px-1 py-px font-mono text-[9px] uppercase',
                              isDraft
                                ? 'border-[var(--accent)]/55 text-[var(--accent)]'
                                : 'border-[var(--border)] text-[var(--muted)]',
                            )}
                          >
                            {stateLabel}
                          </span>
                          {op.token_estimate > 0 && (
                            <span className="font-mono text-[9.5px] tabular-nums text-[var(--muted)]/80">
                              ~{op.token_estimate}t
                            </span>
                          )}
                        </div>
                        {op.subfile && (
                          <div className="mt-0.5 truncate font-mono text-[10px] text-[var(--muted)]">
                            file: {op.subfile}
                          </div>
                        )}
                      </button>

                      <div className="flex shrink-0 items-center gap-1">
                        {hasPreview && (
                          <ZenkoTooltip
                            label={isExpanded ? 'Hide preview' : op.diff ? 'Inspect diff' : 'Inspect skill'}
                            side="top"
                          >
                            <button
                              type="button"
                              onClick={() => setExpandedIdx(isExpanded ? null : idx)}
                              className={cn(
                                'inline-flex h-6 cursor-pointer items-center gap-1 rounded-md border px-1.5 font-mono text-[10px] transition-colors',
                                isExpanded
                                  ? 'border-[var(--accent)]/45 bg-[var(--surface)] text-[var(--accent)]'
                                  : 'border-transparent text-[var(--muted)] hover:border-[var(--border)] hover:bg-[var(--surface)] hover:text-[var(--fg)]',
                              )}
                            >
                              <FileCode2 size={10.5} />
                              <span>{isExpanded ? 'Hide' : op.diff ? 'Diff' : 'View'}</span>
                            </button>
                          </ZenkoTooltip>
                        )}

                        {isDraft && (
                          <button
                            type="button"
                            disabled={busy}
                            onClick={() => handleApprove(op.slug)}
                            className="inline-flex h-6 cursor-pointer items-center gap-1 rounded-md border border-[var(--accent)]/55 bg-[var(--surface)] px-2 font-mono text-[10px] text-[var(--accent)] transition-colors hover:bg-[var(--accent)] hover:text-[var(--primary-fg)] disabled:opacity-45"
                          >
                            <Check size={10} />
                            <span>Approve</span>
                          </button>
                        )}

                        {!isDraft && !isDeleted && (
                          <ZenkoTooltip label={enabled ? 'Disable skill' : 'Enable skill'} side="top">
                            <button
                              type="button"
                              disabled={busy}
                              onClick={() => handleToggle(op.slug, !enabled)}
                              className="inline-flex h-6 cursor-pointer items-center gap-1 rounded-md border border-[var(--border)] bg-[var(--surface)] px-1.5 font-mono text-[10px] text-[var(--fg)] transition-colors hover:border-[var(--accent)]/55 hover:text-[var(--accent)] disabled:opacity-45"
                            >
                              <Sliders size={10} />
                              <span>{enabled ? 'Off' : 'On'}</span>
                            </button>
                          </ZenkoTooltip>
                        )}

                        {op.snapshot_id && (
                          <ZenkoTooltip
                            label={isDeleted ? 'Restore deleted skill' : 'Rollback to previous version'}
                            side="top"
                          >
                            <button
                              type="button"
                              disabled={busy}
                              onClick={() => handleRollback(op.slug, op.snapshot_id!)}
                              className="inline-flex h-6 cursor-pointer items-center gap-1 rounded-md border border-[var(--border)] bg-[var(--surface)] px-1.5 font-mono text-[10px] text-[var(--fg)] transition-colors hover:border-[var(--accent)]/55 hover:text-[var(--accent)] disabled:opacity-45"
                            >
                              <RotateCcw size={10} />
                              <span>{isDeleted ? 'Restore' : 'Undo'}</span>
                            </button>
                          </ZenkoTooltip>
                        )}

                        {!isDeleted && source !== 'builtin' && (
                          <ZenkoTooltip label="Delete skill (keeps .history backup)" side="top">
                            <button
                              type="button"
                              disabled={busy}
                              aria-label={`Delete ${op.slug}`}
                              onClick={() => handleDelete(op.slug)}
                              className="inline-flex h-6 w-6 cursor-pointer items-center justify-center rounded-md border border-transparent text-[var(--muted)] transition-colors hover:border-[var(--border)] hover:bg-[var(--surface)] hover:text-[var(--fg)] disabled:opacity-45"
                            >
                              <Trash2 size={10.5} />
                            </button>
                          </ZenkoTooltip>
                        )}
                      </div>
                    </div>

                    {isExpanded && (
                      <div className="mt-2 border-t border-[var(--border)]/60 pt-2 font-mono text-[10px]">
                        {((op.triggers && op.triggers.length > 0) ||
                          (op.allowed_tools && op.allowed_tools.length > 0)) && (
                          <div className="mb-1.5 flex flex-wrap gap-x-3 gap-y-0.5 text-[9.5px] text-[var(--muted)]">
                            {op.triggers && op.triggers.length > 0 && (
                              <span>triggers: {op.triggers.join(', ')}</span>
                            )}
                            {op.allowed_tools && op.allowed_tools.length > 0 && (
                              <span>tools: {op.allowed_tools.join(', ')}</span>
                            )}
                          </div>
                        )}
                        {op.lint_warnings && op.lint_warnings.length > 0 && (
                          <div className="mb-1.5 rounded-md border border-[var(--border)] bg-[var(--surface)] px-2 py-1.5 text-[9.5px] text-[var(--muted)]">
                            <div className="mb-0.5 font-medium text-[var(--fg)]/85">
                              Lint notes ({op.lint_warnings.length})
                            </div>
                            {op.lint_warnings.map((w, wi) => (
                              <div key={wi} className="leading-snug">
                                • {w}
                              </div>
                            ))}
                          </div>
                        )}
                        <CompactScrollArea
                          autoHeight
                          className="rounded-md border border-[var(--border)] bg-[var(--surface)]"
                          viewportClassName="max-h-40 p-2 pr-3"
                        >
                          <pre className="whitespace-pre-wrap text-[9.5px] leading-relaxed text-[var(--fg)]/85">
                            {op.diff || live?.content || '(No diff or content preview available)'}
                          </pre>
                        </CompactScrollArea>
                      </div>
                    )}
                  </div>
                )
              })}
            </div>
          </CompactScrollArea>
        </PopoverContent>
      </Popover>
    </ZenkoTooltip>
  )
}
