'use client'

import { memo, useMemo, useState } from 'react'
import {
  BookOpen,
  Bot,
  Brain,
  ChevronDown,
  ChevronRight,
  Database,
  FileText,
  GitBranch,
  Layers,
  Network,
  RotateCcw,
  Sparkles,
  Zap,
  type LucideIcon,
} from 'lucide-react'
import { extractMemoryAndSkillChips, extractJsonField, parseUnifiedDiff } from '@/lib/elements'
import { resolveComponentChrome } from '@/lib/chrome'
import type {
  BrainstormSpec,
  ComponentSlots,
  OrchestratorStatus,
  SkillCrudOperation,
} from '@/lib/types'
import { cn } from '@/lib/utils'
import { MemoryChip } from '@/components/ui/chatcn/memory-chip'
import { MemoryChips as AuiMemoryChips } from '@/components/assistant-ui/elements/memory-chips'
import { AnimatedBadge } from '@/components/beui-kit/components/motion/animated-badge'
import { ChangedFiles } from '@/components/ui/chatcn/changed-files'
import {
  ResearchProgress,
  type ResearchActivity,
  type ResearchCurrent,
  type ResearchPhase,
  type ResearchPlanStep,
  type ResearchStatus,
} from '@/components/ui/chatcn/research-progress'
import { extractSourcesFromTurn, unwrapNormalizedTool } from '@/components/chat/ChatCnToolRenderer'
import type { NormalizedToolStep } from '@/components/chat/ChatElements'
import { FileTree as AuiFileTree } from '@/components/assistant-ui/elements/file-tree'
import { AiElementsChainOfThought, AiElementsFileTree } from '@/components/ai-elements'
import {
  FileTree as BeuiFileTree,
  FileTreeFile as BeuiFileTreeFile,
  FileTreeFolder as BeuiFileTreeFolder,
} from '@/components/beui-kit/components/motion/file-tree'
import { ErrorState as AuiErrorState } from '@/components/assistant-ui/elements/error-state'
import { StoppedRun as AuiStoppedRun } from '@/components/assistant-ui/elements/stopped-run'
import {
  Alert as EaseAlert,
  AlertDescription as EaseAlertDescription,
  AlertTitle as EaseAlertTitle,
} from '@/components/easeui/alert'
import {
  Alert as BeuiMotionAlert,
  AlertContent as BeuiMotionAlertContent,
  AlertDescription as BeuiMotionAlertDescription,
  AlertIcon as BeuiMotionAlertIcon,
  AlertTitle as BeuiMotionAlertTitle,
} from '@/components/beui-kit/components/motion/alert'
import { MessageError } from '@/components/ui/chatcn/message-error'
import { MessageStatus } from '@/components/ui/chatcn/message'

export type ActivityBadgeCategory = 'skill' | 'workflow' | 'memory' | 'graph' | 'vault' | 'subagent'

export interface ZenkoActivityBadgeItem {
  id: string
  category: ActivityBadgeCategory
  prefix: string
  label: string
  action?: string
  mutated: boolean
  change: 'existing' | 'added' | 'updated' | 'deleted'
}

const CATEGORY_ICON_MAP: Readonly<Record<ActivityBadgeCategory, LucideIcon>> = {
  skill: Sparkles,
  workflow: GitBranch,
  memory: Brain,
  graph: Network,
  vault: BookOpen,
  subagent: Bot,
}

const KIND_TO_CATEGORY: Readonly<Record<string, ActivityBadgeCategory>> = {
  skill: 'skill',
  workflow: 'workflow',
  loop: 'workflow',
  memory: 'memory',
  graph: 'graph',
  brain: 'graph',
  okf: 'graph',
  research_vault: 'vault',
  host: 'vault',
  sessions: 'memory',
  subagent: 'subagent',
}

export function buildTurnActivityBadges(
  tools: readonly {
    name: string
    args_preview?: string
    raw_args?: unknown
    content?: string
    is_error?: boolean
  }[],
  skillCruds: readonly SkillCrudOperation[] = [],
  chatSlot?: ComponentSlots['chat_page'],
): ZenkoActivityBadgeItem[] {
  if (chatSlot?.activity_badges_position === 'hidden') return []
  const showMemory = chatSlot?.chatcn_show_memory_chips !== false
  const showSkills = chatSlot?.show_skill_badges !== false
  const showWorkflows = chatSlot?.show_workflow_badges !== false
  const showGraph = chatSlot?.show_graph_badges !== false
  const showVault = chatSlot?.show_vault_badges !== false
  const showSubagents = chatSlot?.chatcn_show_subagents !== false

  const extracted = extractMemoryAndSkillChips(tools)
  const items: ZenkoActivityBadgeItem[] = []
  const seen = new Set<string>()

  const pushUnique = (item: ZenkoActivityBadgeItem) => {
    const allowed =
      (item.category === 'memory' && showMemory) ||
      (item.category === 'skill' && showSkills) ||
      (item.category === 'workflow' && showWorkflows) ||
      (item.category === 'graph' && showGraph) ||
      (item.category === 'vault' && showVault) ||
      (item.category === 'subagent' && showSubagents)
    if (!allowed) return
    const key = `${item.category}:${item.label.toLowerCase()}`
    if (seen.has(key)) return
    seen.add(key)
    items.push(item)
  }

  for (const crud of skillCruds) {
    const label = (crud.slug || crud.name || 'skill').trim()
    const act = (crud.action || 'updated').trim()
    pushUnique({
      id: `skill-crud-${crud.slug}-${act}-${items.length}`,
      category: 'skill',
      prefix: 'skill',
      label,
      action: act,
      mutated: true,
      change: act === 'delete' ? 'deleted' : act === 'create' ? 'added' : 'updated',
    })
  }

  for (const b of extracted.badges) {
    const category = KIND_TO_CATEGORY[b.kind] || 'vault'
    pushUnique({
      id: b.id,
      category,
      prefix: b.prefix,
      label: b.label,
      action: b.change !== 'existing' ? b.actionLabel || 'updated' : b.actionLabel,
      mutated: b.change !== 'existing',
      change: b.change ?? 'existing',
    })
  }

  for (const t of tools) {
    const lower = (t.name || '').toLowerCase()
    if (lower === 'subagent' || lower === 'spawn_subagent' || lower === 'invoke_subagent') {
      const role = extractJsonField(t.args_preview, ['role', 'name', 'agent']) || 'subagent'
      pushUnique({
        id: `subagent-${role}-${items.length}`,
        category: 'subagent',
        prefix: 'agent',
        label: role,
        action: t.is_error ? 'failed' : 'ran',
        mutated: true,
        change: 'updated',
      })
    }
  }

  return items.slice(0, 10)
}

/**
 * Renders live turn activity badges for Skills, Memory updates, Knowledge Graph,
 * Research Vault, Workflows, and Subagents — honoring all 6 badge styles + chrome.
 */
export const ZenkoActivityBadgesBar = memo(function ZenkoActivityBadgesBar({
  items,
  chatSlot,
  compact = false,
  className,
}: {
  items: readonly ZenkoActivityBadgeItem[]
  chatSlot?: ComponentSlots['chat_page']
  compact?: boolean
  className?: string
}) {
  if (items.length === 0) return null
  const variant = chatSlot?.chatcn_memory_chip_variant || 'chatcn'
  const chrome = resolveComponentChrome(chatSlot, 'chatcn_memory_chip')

  if (variant === 'aui_memory_chips') {
    if (compact) {
      return (
        <div
          data-slot="zenko-activity-badges"
          data-variant="aui_memory_chips"
          data-compact="true"
          className={cn('inline-flex flex-wrap items-center gap-1.5 [overflow-wrap:normal]', className)}
        >
          {items.map((it) => {
            const Icon = CATEGORY_ICON_MAP[it.category] || Database
            return (
              <span
                key={it.id}
                className={cn(
                  'inline-flex max-w-full shrink-0 items-center gap-1 rounded-full border border-[var(--border)] bg-[var(--card)]/85 px-2 py-0.5 font-mono text-[10.5px] leading-tight whitespace-nowrap text-[var(--fg)]/85',
                  chrome,
                )}
              >
                <Icon className="size-2.5 shrink-0 text-[var(--accent)]" />
                <span className="max-w-[140px] truncate">
                  {it.prefix}: {it.label}
                </span>
              </span>
            )
          })}
        </div>
      )
    }
    return (
      <div data-slot="zenko-activity-badges" data-variant="aui_memory_chips" className={cn('mt-3', className)}>
        <AuiMemoryChips
          label="Turn activity"
          className={chrome}
          chips={items.map((it) => ({
            id: it.id,
            text: it.mutated && it.action ? `${it.prefix}: ${it.label} · ${it.action}` : `${it.prefix}: ${it.label}`,
            change: it.change === 'deleted' ? 'updated' : it.change,
          }))}
        />
      </div>
    )
  }

  if (variant === 'beui_animated_badge') {
    return (
      <div
        data-slot="zenko-activity-badges"
        data-variant="beui_animated_badge"
        className={cn(
          compact ? 'inline-flex flex-wrap items-center gap-1.5 [overflow-wrap:normal]' : 'mt-2.5 flex flex-wrap items-center gap-1.5 [overflow-wrap:normal]',
          className,
        )}
      >
        {items.map((it) => {
          const Icon = CATEGORY_ICON_MAP[it.category] || Database
          return (
            <AnimatedBadge
              key={it.id}
              status={it.mutated ? 'info' : 'neutral'}
              size="sm"
              icon={<Icon className="size-3 shrink-0 text-[var(--accent)]" />}
              className={cn('max-w-full whitespace-nowrap [overflow-wrap:normal]', chrome)}
            >
              <span className="inline-flex min-w-0 items-center gap-1 whitespace-nowrap">
                <span className="shrink-0">{it.prefix}:</span>
                <span className="min-w-0 max-w-[180px] truncate">{it.label}</span>
                {it.mutated && it.action ? (
                  <span className="shrink-0 opacity-75">· {it.action}</span>
                ) : null}
              </span>
            </AnimatedBadge>
          )
        })}
      </div>
    )
  }

  if (variant === 'pill_glow' || variant === 'minimal_outline' || variant === 'segmented_tag') {
    return (
      <div
        data-slot="zenko-activity-badges"
        data-variant={variant}
        className={cn(
          compact ? 'inline-flex flex-wrap items-center gap-1.5 [overflow-wrap:normal]' : 'mt-2.5 flex flex-wrap items-center gap-1.5 [overflow-wrap:normal]',
          className,
        )}
      >
        {items.map((it) => {
          const Icon = CATEGORY_ICON_MAP[it.category] || Database
          if (variant === 'segmented_tag') {
            return (
              <span
                key={it.id}
                className={cn(
                  'inline-flex max-w-full shrink-0 items-center overflow-hidden rounded-md border border-[var(--border)] bg-[var(--card)] font-mono text-[11px] leading-tight whitespace-nowrap [overflow-wrap:normal]',
                  chrome,
                )}
              >
                <span className="inline-flex shrink-0 items-center gap-1 bg-[color-mix(in_srgb,var(--accent)_14%,var(--surface))] px-1.5 py-0.5 text-[10px] font-semibold tracking-wider text-[var(--accent)] uppercase">
                  <Icon className="size-2.5 shrink-0" />
                  {it.prefix}
                </span>
                <span className="inline-flex min-w-0 items-center gap-1 px-2 py-0.5 text-[var(--fg)]/90">
                  <span className="min-w-0 max-w-[180px] truncate">{it.label}</span>
                  {it.mutated && it.action ? (
                    <span className="shrink-0 text-[var(--muted)]">· {it.action}</span>
                  ) : null}
                </span>
              </span>
            )
          }
          if (variant === 'minimal_outline') {
            return (
              <span
                key={it.id}
                className={cn(
                  'inline-flex max-w-full shrink-0 items-center gap-1.5 rounded-md border border-[var(--border)] bg-transparent px-2 py-0.5 font-mono text-[11px] leading-tight whitespace-nowrap text-[var(--muted)] [overflow-wrap:normal]',
                  chrome,
                )}
              >
                <Icon className="size-3 shrink-0 text-[var(--accent)]/85" />
                <span className="min-w-0 max-w-[180px] truncate text-[var(--fg)]/85">{it.label}</span>
                {it.mutated && it.action ? (
                  <span className="shrink-0 text-[10px] text-[var(--accent)]">{it.action}</span>
                ) : null}
              </span>
            )
          }
          return (
            <span
              key={it.id}
              className={cn(
                'inline-flex max-w-full shrink-0 items-center gap-1.5 rounded-md border border-[var(--accent)]/30 bg-[color-mix(in_srgb,var(--accent)_10%,var(--card))] px-2 py-0.5 font-mono text-[11px] leading-tight whitespace-nowrap text-[var(--fg)] [overflow-wrap:normal]',
                chrome,
              )}
            >
              <Icon className="size-3 shrink-0 text-[var(--accent)]" />
              <span className="shrink-0 text-[var(--muted)]">{it.prefix}:</span>
              <span className="min-w-0 max-w-[180px] truncate">{it.label}</span>
              {it.mutated && it.action ? (
                <span className="shrink-0 rounded bg-[color-mix(in_srgb,var(--accent)_16%,transparent)] px-1 py-px text-[10px] text-[var(--accent)]">
                  {it.action}
                </span>
              ) : null}
            </span>
          )
        })}
      </div>
    )
  }

  return (
    <div
      data-slot="zenko-activity-badges"
      data-variant="chatcn"
      className={cn(
        compact ? 'inline-flex flex-wrap items-center gap-1.5 [overflow-wrap:normal]' : 'mt-2.5 flex flex-wrap items-center gap-1.5 [overflow-wrap:normal]',
        className,
      )}
    >
      {items.map((it) => {
        const badgeText =
          it.mutated && it.action
            ? `${it.prefix}: ${it.label} · ${it.action}`
            : `${it.prefix}: ${it.label}`
        return (
          <MemoryChip
            key={it.id}
            kind={it.change === 'deleted' ? 'forgotten' : it.mutated ? 'updated' : 'referenced'}
            label={badgeText}
            className={cn(
              'max-w-full shrink-0 rounded-md border border-[var(--border)] bg-[var(--card)] px-2 py-0.5 text-[11px] leading-tight whitespace-nowrap [overflow-wrap:normal]',
              chrome,
            )}
            memories={[{ id: it.id, text: badgeText }]}
          />
        )
      })}
    </div>
  )
})

/* ── Turn Orchestrator Stage Badge (Active & Persisted Across Completion) ──── */

const ORCHESTRATOR_TIER_LABELS: Readonly<Record<string, string>> = {
  direct: 'Direct',
  standard: 'Standard',
  deep: 'Deep',
  orchestrated: 'Orchestrated',
}

const ORCHESTRATOR_STAGE_LABELS: Readonly<Record<string, string>> = {
  triaged: 'Ready',
  prefix_cache: 'Cached',
  model_booster: 'Boost',
  compaction: 'Compacted',
  budget_guard: 'Budget',
  final_synthesis: 'Summary',
  synthesis: 'Summary',
  verifying: 'Verify',
  planning: 'Plan',
  delegating: 'Delegate',
  completed: 'Done',
}

const ORCHESTRATOR_BADGE_STYLE_CLASSES: Readonly<Record<string, string>> = {
  bordered_chip:
    'rounded-md border border-[var(--border)] bg-[var(--card)] px-2 py-0.5 font-mono text-[11px] leading-tight text-[var(--muted)]',
  border_only:
    'rounded-md border border-[var(--border)] bg-transparent px-2 py-0.5 font-mono text-[11px] leading-tight text-[var(--muted)]',
  soft_fill:
    'rounded-md border border-transparent bg-[var(--card)] px-2 py-0.5 font-mono text-[11px] leading-tight text-[var(--muted)]',
  accent_tint:
    'rounded-md border border-[var(--accent)]/35 bg-[color-mix(in_srgb,var(--accent)_11%,transparent)] px-2 py-0.5 font-mono text-[11px] leading-tight text-[var(--accent)]',
  minimal_text: 'px-0.5 py-0.5 font-mono text-[11px] leading-tight text-[var(--muted)]',
}

function humanizeSnakeLabel(raw: string): string {
  const cleaned = raw.trim()
  if (!cleaned) return ''
  const parts = cleaned.split('_').filter(Boolean)
  if (parts.length === 0) return cleaned
  return parts
    .map((p) => (p.length > 0 ? p[0].toUpperCase() + p.slice(1).toLowerCase() : ''))
    .join(' ')
}

export const LiveOrchestratorPill = memo(function LiveOrchestratorPill({
  status,
  live = false,
  chatSlot,
  className,
}: {
  status?: OrchestratorStatus | null
  live?: boolean
  chatSlot?: ComponentSlots['chat_page']
  className?: string
}) {
  if (!status || (!status.tier && !status.stage)) return null
  const tierKey = (status.tier || 'standard').toLowerCase()
  const stageKey = (status.stage || '').toLowerCase()
  const tierLabel = ORCHESTRATOR_TIER_LABELS[tierKey] || humanizeSnakeLabel(status.tier || 'standard')
  const stageLabel = stageKey
    ? ORCHESTRATOR_STAGE_LABELS[stageKey] || humanizeSnakeLabel(status.stage)
    : ''
  const badgeStyleKey =
    chatSlot?.model_badge_style && chatSlot.model_badge_style !== 'hidden'
      ? chatSlot.model_badge_style
      : 'bordered_chip'
  const baseCls =
    ORCHESTRATOR_BADGE_STYLE_CLASSES[badgeStyleKey] || ORCHESTRATOR_BADGE_STYLE_CLASSES.bordered_chip
  const chrome = resolveComponentChrome(chatSlot, 'chatcn_memory_chip')

  return (
    <span
      data-slot="live-orchestrator-pill"
      data-state={live ? 'live' : 'complete'}
      className={cn(
        'inline-flex max-w-full shrink-0 items-center gap-1.5 whitespace-nowrap [overflow-wrap:normal]',
        baseCls,
        chrome,
        className,
      )}
      title={status.detail || `${tierLabel}${stageLabel ? ` · ${stageLabel}` : ''}`}
    >
      <Zap
        aria-hidden="true"
        className={cn('size-2.5 shrink-0 text-[var(--accent)]', live && 'animate-pulse')}
      />
      <span className="shrink-0 whitespace-nowrap font-medium text-[var(--fg)]/85">{tierLabel}</span>
      {stageLabel && stageLabel.toLowerCase() !== tierLabel.toLowerCase() ? (
        <>
          <span aria-hidden="true" className="shrink-0 opacity-40">
            ·
          </span>
          <span className="min-w-0 max-w-[120px] truncate text-[var(--muted)]">{stageLabel}</span>
        </>
      ) : null}
    </span>
  )
})

/* ── Brainstorm Spec Card (previously parsed in ChatStream but never rendered!) ── */

export const BrainstormSpecCard = memo(function BrainstormSpecCard({
  spec,
  className,
}: {
  spec: BrainstormSpec
  className?: string
}) {
  const [open, setOpen] = useState(false)
  const chosen = spec.options.find((o) => o.id === spec.selected_option_id)

  return (
    <div
      data-slot="brainstorm-spec-card"
      className={cn(
        'mt-3 overflow-hidden rounded-[var(--radius)] border border-[var(--border)] bg-[var(--surface)]/75',
        className,
      )}
    >
      <button
        type="button"
        onClick={() => setOpen((o) => !o)}
        aria-expanded={open}
        className="flex w-full cursor-pointer items-center justify-between gap-2 px-3 py-2 text-left transition-colors hover:bg-[var(--card)]/65"
      >
        <span className="inline-flex min-w-0 items-center gap-2">
          <Layers className="size-3.5 shrink-0 text-[var(--accent)]" />
          <span className="truncate text-[12.5px] font-medium text-[var(--fg)]">
            Design Spec{chosen ? ` · ${chosen.title}` : ''}
          </span>
          {spec.stage ? (
            <span className="rounded-full border border-[var(--border)] bg-[var(--card)] px-1.5 py-px font-mono text-[10px] uppercase text-[var(--muted)]">
              {spec.stage}
            </span>
          ) : null}
        </span>
        {open ? (
          <ChevronDown className="size-3.5 shrink-0 text-[var(--muted)]" />
        ) : (
          <ChevronRight className="size-3.5 shrink-0 text-[var(--muted)]" />
        )}
      </button>
      {open ? (
        <div className="flex flex-col gap-2 border-t border-[var(--border)]/65 px-3 py-2.5 text-[12px] text-[var(--muted)]">
          <p className="text-[var(--fg)]/90">{spec.problem}</p>
          {spec.selection_rationale ? (
            <p className="border-l-2 border-[var(--accent)]/55 pl-2.5 text-[11.5px]">
              {spec.selection_rationale}
            </p>
          ) : null}
          {spec.invariants.length > 0 ? (
            <div className="flex flex-wrap gap-1.5 pt-0.5">
              {spec.invariants.slice(0, 5).map((inv, idx) => (
                <span
                  key={idx}
                  className="rounded-md border border-[var(--border)] bg-[var(--card)]/70 px-2 py-0.5 font-mono text-[10.5px] text-[var(--fg)]/80"
                >
                  {inv}
                </span>
              ))}
            </div>
          ) : null}
        </div>
      ) : null}
    </div>
  )
})

/* ── Turn Changed Files Manifest ──────────────────────────────────────────── */

const EDIT_TOOL_NAMES = new Set([
  'edit_file',
  'file_edit',
  'patch_file',
  'apply_patch',
  'write_file',
  'file_write',
  'create_file',
])

export const TurnChangedFilesManifest = memo(function TurnChangedFilesManifest({
  tools,
  chatSlot,
}: {
  tools: readonly {
    name: string
    args_preview?: string
    raw_args?: unknown
    diff?: string | null
    is_error?: boolean
  }[]
  chatSlot: ComponentSlots['chat_page']
}) {
  const files = useMemo(() => {
    const byPath = new Map<
      string,
      { path: string; status: 'added' | 'modified' | 'deleted'; additions: number; deletions: number }
    >()
    for (const t of tools) {
      if (t.is_error) continue
      const lower = (t.name || '').toLowerCase()
      if (!t.diff && !EDIT_TOOL_NAMES.has(lower)) continue
      const parsed = t.diff ? parseUnifiedDiff(t.diff) : null
      const argPath = extractJsonField(t.args_preview, ['path', 'file_path', 'file', 'target'])
      const filePath = (argPath || parsed?.filename || '').trim()
      if (!filePath || filePath === 'patch.diff') continue
      const prev = byPath.get(filePath)
      const isCreate = lower === 'write_file' || lower === 'file_write' || lower === 'create_file'
      byPath.set(filePath, {
        path: filePath,
        status: prev?.status || (isCreate && !t.diff ? 'added' : 'modified'),
        additions: (prev?.additions || 0) + (parsed?.additions || 0),
        deletions: (prev?.deletions || 0) + (parsed?.deletions || 0),
      })
    }
    return Array.from(byPath.values())
  }, [tools])

  if (chatSlot.chatcn_show_changed_files === false || files.length === 0) return null

  const variant = chatSlot.chatcn_changed_files_variant || 'card'
  const chrome = resolveComponentChrome(chatSlot, 'chatcn_changed_files')

  return (
    <div data-slot="turn-changed-files" className="mt-3">
      {variant === 'beui_file_tree' ? (
        <BeuiFileTree
          defaultExpandedIds={['changed-root']}
          defaultValue={files[0]?.path ?? null}
          className={chrome}
        >
          <BeuiFileTreeFolder value="changed-root" name={`Changed files (${files.length})`}>
            {files.map((f) => (
              <BeuiFileTreeFile
                key={f.path}
                value={f.path}
                name={
                  f.additions > 0 || f.deletions > 0
                    ? `${f.path} (+${f.additions}/-${f.deletions})`
                    : f.path
                }
              />
            ))}
          </BeuiFileTreeFolder>
        </BeuiFileTree>
      ) : variant === 'aui_file_tree' ? (
        <AuiFileTree
          title={`Changed files (${files.length})`}
          visibleCount={files.length}
          totalAdditions={files.reduce((sum, f) => sum + f.additions, 0)}
          totalDeletions={files.reduce((sum, f) => sum + f.deletions, 0)}
          className={chrome}
          nodes={files.map((f) => ({
            name: f.path,
            path: f.path,
            depth: 0,
            kind: 'file' as const,
            additions: f.additions,
            deletions: f.deletions,
          }))}
        />
      ) : variant === 'ai_elements_file_tree' ? (
        <AiElementsFileTree
          className={chrome}
          nodes={files.map((f) => ({
            name: f.path,
            path: f.path,
            kind: 'file' as const,
          }))}
        />
      ) : (
        <ChangedFiles
          variant={variant === 'plain' ? 'plain' : 'card'}
          files={files}
          className={chrome}
        />
      )}
    </div>
  )
})

export const BeuiNoticeCard = memo(function BeuiNoticeCard({
  tone = 'info',
  title,
  description,
  className,
}: {
  tone?: 'info' | 'warning' | 'destructive' | 'success'
  title: string
  description?: string
  className?: string
}) {
  return (
    <BeuiMotionAlert variant={tone} className={className}>
      <BeuiMotionAlertIcon />
      <BeuiMotionAlertContent>
        <BeuiMotionAlertTitle>{title}</BeuiMotionAlertTitle>
        {description ? <BeuiMotionAlertDescription>{description}</BeuiMotionAlertDescription> : null}
      </BeuiMotionAlertContent>
    </BeuiMotionAlert>
  )
})

/* ── Customizable Error State & Stopped Run Renderers ─────────────────────── */

export const TurnErrorRenderer = memo(function TurnErrorRenderer({
  title,
  detail,
  retrying,
  onRetry,
  chatSlot,
}: {
  title: string
  detail: string
  retrying?: boolean
  onRetry?: () => void
  chatSlot: ComponentSlots['chat_page']
}) {
  const variant = chatSlot.chatcn_error_state_variant || 'aui_error_state'
  const chrome = resolveComponentChrome(chatSlot, 'chatcn_error_state', {
    padIfStyled: 'px-3 py-2',
  })

  if (variant === 'aui_error_state') {
    return (
      <AuiErrorState
        title={title}
        detail={detail}
        retrying={Boolean(retrying)}
        onRetry={() => {
          if (!retrying) onRetry?.()
        }}
        className={chrome}
      />
    )
  }

  if (variant === 'easeui_alert') {
    return (
      <EaseAlert variant="destructive" className={chrome}>
        <div className="min-w-0 flex-1">
          <EaseAlertTitle>{title}</EaseAlertTitle>
          <EaseAlertDescription>{detail}</EaseAlertDescription>
        </div>
        {onRetry && !retrying ? (
          <button
            type="button"
            onClick={onRetry}
            className="inline-flex shrink-0 cursor-pointer items-center gap-1 rounded-md border border-[var(--border)] bg-[var(--card)] px-2.5 py-1 text-[11.5px] font-medium text-[var(--fg)] hover:border-[var(--accent)]"
          >
            <RotateCcw className="size-3" />
            Retry
          </button>
        ) : null}
      </EaseAlert>
    )
  }

  if (variant === 'beui_alert') {
    return (
      <BeuiMotionAlert variant="destructive" className={chrome}>
        <BeuiMotionAlertIcon />
        <BeuiMotionAlertContent>
          <BeuiMotionAlertTitle>{title}</BeuiMotionAlertTitle>
          <BeuiMotionAlertDescription>{detail}</BeuiMotionAlertDescription>
        </BeuiMotionAlertContent>
        {onRetry && !retrying ? (
          <button
            type="button"
            onClick={onRetry}
            className="inline-flex shrink-0 cursor-pointer items-center gap-1 rounded-md border border-[var(--border)] bg-[var(--card)] px-2.5 py-1 text-[11.5px] font-medium text-[var(--fg)] hover:border-[var(--accent)]"
          >
            <RotateCcw className="size-3" />
            Retry
          </button>
        ) : null}
      </BeuiMotionAlert>
    )
  }

  if (variant === 'compact_bar') {
    return (
      <div
        data-slot="compact-error-bar"
        className={cn(
          'flex items-center justify-between gap-3 rounded-[var(--radius)] border border-[var(--destructive)]/40 bg-[color-mix(in_srgb,var(--destructive)_8%,var(--surface))] px-3 py-2 text-[12px]',
          chrome,
        )}
      >
        <span className="truncate text-[var(--fg)]">
          {title} — {detail}
        </span>
        {onRetry && !retrying ? (
          <button
            type="button"
            onClick={onRetry}
            className="shrink-0 cursor-pointer font-mono text-[11px] font-medium text-[var(--accent)] hover:underline"
          >
            Retry
          </button>
        ) : null}
      </div>
    )
  }

  return (
    <MessageError
      title={title}
      details={detail}
      onRetry={!retrying ? onRetry : undefined}
      className={chrome}
    />
  )
})

export const StoppedRunRenderer = memo(function StoppedRunRenderer({
  words,
  reason,
  onContinue,
  onDiscard,
  chatSlot,
}: {
  words: readonly string[]
  reason: string
  onContinue?: () => void
  onDiscard?: () => void
  chatSlot: ComponentSlots['chat_page']
}) {
  const variant = chatSlot.chatcn_error_state_variant || 'aui_error_state'
  const chrome = resolveComponentChrome(chatSlot, 'chatcn_error_state')

  if (variant === 'aui_stopped_run') {
    return (
      <div className="mt-2.5">
        <AuiStoppedRun
          words={words.length > 0 ? words : ['Generation', 'paused']}
          reason={reason}
          onContinue={onContinue}
          onDiscard={onDiscard}
          className={chrome}
        />
      </div>
    )
  }

  return (
    <div className={cn('mt-2 flex items-center gap-2', chrome)}>
      <MessageStatus onContinue={onContinue} />
      {onDiscard ? (
        <button
          type="button"
          onClick={onDiscard}
          className="chatcn-text-12 text-chatcn-fg-subtle hover:text-chatcn-fg cursor-pointer"
        >
          Dismiss
        </button>
      ) : null}
    </div>
  )
})

const RESEARCH_SEARCH_TOOLS = new Set(['zsearch', 'web_search', 'research_vault', 'zsearch_recall'])
const RESEARCH_READ_TOOLS = new Set(['web_fetch', 'fetch_url', 'zcrawl', 'zbrowser'])

/**
 * Live multi-step Research Progress tracker rendered automatically when Zenko runs
 * multi-step web research (`zsearch`, `web_search`, `zcrawl`, `web_fetch`, `research_vault`).
 * Honors `chatcn_research_variant` (`card`, `plain`, `ai_elements_cot`) and independent
 * `component_chrome.chatcn_research_progress` border/radius/background overrides.
 */
export const TurnResearchProgress = memo(function TurnResearchProgress({
  tools,
  isRunning,
  hasFinalText,
  startedAt,
  durationMs,
  chatSlot,
}: {
  tools: readonly NormalizedToolStep[]
  isRunning: boolean
  hasFinalText: boolean
  startedAt?: number
  durationMs?: number
  chatSlot: ComponentSlots['chat_page']
}) {
  const research = useMemo(() => {
    const steps: Array<{
      tool: NormalizedToolStep
      kind: 'search' | 'read'
      text: string
      url?: string
    }> = []
    let hasCrawl = false
    for (const raw of tools) {
      const tool = unwrapNormalizedTool(raw)
      const lower = (tool.name || '').toLowerCase()
      const isSearch = RESEARCH_SEARCH_TOOLS.has(lower)
      const isRead = RESEARCH_READ_TOOLS.has(lower)
      if (!isSearch && !isRead) continue
      if (lower === 'zcrawl') hasCrawl = true
      const query = extractJsonField(tool.args_preview, ['query', 'q', 'topic', 'pattern', 'slug'])
      const url = extractJsonField(tool.args_preview, ['url', 'href'])
      const label = query || url || tool.name
      steps.push({
        tool,
        kind: isSearch ? 'search' : 'read',
        text: label.length > 96 ? `${label.slice(0, 95)}…` : label,
        url,
      })
    }
    // Only engage multi-step ResearchProgress for real multi-step research runs (2+ web steps or zcrawl)
    if (steps.length < 2 && !hasCrawl) return null

    const sources = extractSourcesFromTurn(
      steps.map((s) => s.tool),
      '',
    )
    const searchCount = steps.filter((s) => s.kind === 'search').length
    const readSteps = steps.filter((s) => s.kind === 'read')
    const readDone = readSteps.filter((s) => s.tool.status === 'ok').length
    const anyError = steps.every((s) => s.tool.status === 'error')
    const runningStep = [...steps].reverse().find((s) => s.tool.status === 'running')
    const latestStep = runningStep ?? steps[steps.length - 1]

    const status: ResearchStatus = isRunning
      ? 'running'
      : anyError
        ? 'failed'
        : 'complete'
    const phase: ResearchPhase = hasFinalText
      ? 'writing'
      : runningStep?.kind === 'read' || (!runningStep && readSteps.length > 0 && isRunning)
        ? 'reading'
        : 'searching'

    const firstSearch = steps.find((s) => s.kind === 'search')
    const title = firstSearch?.text
      ? `Research · ${firstSearch.text}`
      : `Web research (${steps.length} steps)`

    const current: ResearchCurrent | undefined = latestStep
      ? {
          kind: latestStep.kind,
          text: latestStep.text,
          url: latestStep.url,
        }
      : undefined

    const activity: ResearchActivity[] = steps.map((s, idx) => ({
      id: s.tool.id || `res-${idx}`,
      kind: s.kind,
      text: s.text,
      url: s.url,
    }))

    const plan: ResearchPlanStep[] = [
      {
        id: 'rp-search',
        title: searchCount > 0 ? `Search web (${searchCount} ${searchCount === 1 ? 'query' : 'queries'})` : 'Discover sources',
        status: phase === 'searching' && isRunning ? 'active' : 'done',
      },
      {
        id: 'rp-read',
        title: readSteps.length > 0 ? `Inspect & read sources (${readDone}/${readSteps.length})` : 'Review extracted snippets',
        status:
          status === 'complete' || phase === 'writing'
            ? 'done'
            : phase === 'reading'
              ? 'active'
              : 'pending',
      },
      {
        id: 'rp-synth',
        title: 'Synthesize cited answer',
        status: status === 'complete' ? 'done' : phase === 'writing' ? 'active' : 'pending',
      },
    ]

    return {
      title,
      status,
      phase,
      sourcesFound: Math.max(sources.length, searchCount),
      sourcesRead: Math.max(readDone, status === 'complete' ? Math.min(sources.length, Math.max(readDone, 1)) : readDone),
      current,
      activity,
      plan,
      summary:
        status === 'complete'
          ? `${steps.length} research steps · ${sources.length} ${sources.length === 1 ? 'source' : 'sources'}`
          : undefined,
    }
  }, [tools, isRunning, hasFinalText])

  if (!research) return null

  const rpVar = chatSlot.chatcn_research_variant || 'card'
  const rpChrome = resolveComponentChrome(chatSlot, 'chatcn_research_progress')

  if (rpVar === 'ai_elements_cot') {
    return (
      <div data-slot="turn-research-progress" className="min-w-0">
        <AiElementsChainOfThought
          title={research.title}
          durationLabel={durationMs ? `${Math.max(1, Math.round(durationMs / 1000))}s` : undefined}
          className={rpChrome}
          steps={research.activity.map((item, idx) => ({
            id: item.id,
            label: item.text,
            kind: item.kind === 'search' ? 'search' : 'thought',
            status:
              research.status === 'running' && idx === research.activity.length - 1
                ? 'active'
                : 'complete',
            badges: item.url ? [item.url.replace(/^https?:\/\//, '').split('/')[0]] : undefined,
          }))}
        />
      </div>
    )
  }

  return (
    <div data-slot="turn-research-progress" className="min-w-0">
      <ResearchProgress
        title={research.title}
        status={research.status}
        phase={research.phase}
        variant={rpVar === 'plain' ? 'plain' : 'card'}
        sourcesFound={research.sourcesFound}
        sourcesRead={research.sourcesRead}
        plan={research.plan}
        current={research.current}
        activity={research.activity}
        startedAt={startedAt}
        durationMs={durationMs}
        summary={research.summary}
        className={rpChrome}
      />
    </div>
  )
})

export { FileText as _ActivityFileIcon }
