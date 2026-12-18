'use client'

import { memo, type ReactNode } from 'react'
import { ArrowUpRight, GitBranch, X } from 'lucide-react'
import {
  DrawerIconButton,
  DrawerPillButton,
} from '@/components/chat/composer-drawer/primitives'
import {
  resolveQueueBranchDrawerVariant,
  type QueueBranchDrawerVariant,
} from '@/components/chat/composer-drawer/registry'
import type { ComponentSlots, QueuedPrompt } from '@/lib/types'
import { cn } from '@/lib/utils'

interface QueueBranchRenderProps {
  queuedPrompts: readonly QueuedPrompt[]
  branchEditBanner: boolean
  onPromoteQueued?: (id: string) => void
  onCancelQueued?: (id: string) => void
  onCancelBranchEdit?: () => void
}

function InlineBranchRow({ onCancel, clean = false }: { onCancel?: () => void; clean?: boolean }) {
  return (
    <div
      className={cn(
        'flex h-[30px] items-center justify-between gap-2 text-[12px]',
        clean &&
          '-mx-1.5 rounded-[var(--radius-sm)] px-1.5 transition-colors hover:bg-[var(--surface)]/65',
      )}
    >
      <div className="flex min-w-0 items-center gap-2 text-[var(--fg)]/90">
        <GitBranch className="size-3.5 shrink-0 text-[var(--accent)]" />
        <span className="truncate">Branching from earlier turn</span>
      </div>
      {onCancel ? (
        <DrawerPillButton tone="ghost" compact onClick={onCancel}>
          <X className="size-3" />
          <span>Cancel</span>
        </DrawerPillButton>
      ) : null}
    </div>
  )
}

function QueueRowsBody({
  queuedPrompts,
  branchEditBanner,
  onPromoteQueued,
  onCancelQueued,
  onCancelBranchEdit,
  divided = true,
}: QueueBranchRenderProps & { divided?: boolean }) {
  return (
    <div className={cn(divided ? 'divide-y divide-[var(--border)]/40' : 'flex flex-col gap-0.5')}>
      {branchEditBanner ? <InlineBranchRow onCancel={onCancelBranchEdit} clean={!divided} /> : null}
      {queuedPrompts.map((item, idx) => (
        <div
          key={item.id}
          className={cn(
            'flex h-[30px] items-center justify-between gap-2 text-[12px]',
            !divided &&
              '-mx-1.5 rounded-[var(--radius-sm)] px-1.5 transition-colors hover:bg-[var(--surface)]/65',
          )}
        >
          <div className="flex min-w-0 flex-1 items-center gap-2">
            <span className="w-4 shrink-0 font-mono text-[10.5px] tabular-nums text-[var(--muted)]">
              {String(idx + 1).padStart(2, '0')}
            </span>
            <span className="min-w-0 flex-1 truncate text-[var(--fg)]/90">{item.text}</span>
          </div>
          <div className="flex shrink-0 items-center gap-0.5">
            {onPromoteQueued ? (
              <DrawerPillButton tone="ghost" compact onClick={() => onPromoteQueued(item.id)}>
                <ArrowUpRight className="size-3 text-[var(--accent)]" />
                <span>Steer</span>
              </DrawerPillButton>
            ) : null}
            {onCancelQueued ? (
              <DrawerIconButton
                aria-label="Remove queued prompt"
                onClick={() => onCancelQueued(item.id)}
              >
                <X className="size-3" />
              </DrawerIconButton>
            ) : null}
          </div>
        </div>
      ))}
    </div>
  )
}

function QueueCleanRowsBody(props: QueueBranchRenderProps) {
  return <QueueRowsBody {...props} divided={false} />
}

function CompactChipsBody({
  queuedPrompts,
  branchEditBanner,
  onPromoteQueued,
  onCancelQueued,
  onCancelBranchEdit,
}: QueueBranchRenderProps) {
  return (
    <div className="flex flex-wrap items-center gap-1.5">
      {branchEditBanner ? (
        <span className="inline-flex h-7 items-center gap-1.5 rounded-full border border-[color-mix(in_srgb,var(--accent)_40%,transparent)] bg-[color-mix(in_srgb,var(--accent)_10%,transparent)] px-2.5 text-[11.5px] text-[var(--fg)]">
          <GitBranch className="size-3 text-[var(--accent)]" />
          <span>Branch edit</span>
          {onCancelBranchEdit ? (
            <button
              type="button"
              aria-label="Cancel branch edit"
              onClick={onCancelBranchEdit}
              className="cursor-pointer text-[var(--muted)] hover:text-[var(--fg)]"
            >
              <X className="size-3" />
            </button>
          ) : null}
        </span>
      ) : null}
      {queuedPrompts.map((item, idx) => (
        <span
          key={item.id}
          className="inline-flex h-7 max-w-full items-center gap-1.5 rounded-full border border-[var(--border)] bg-[var(--surface)]/75 px-2.5 text-[11.5px] text-[var(--fg)]"
        >
          <span className="font-mono text-[10px] text-[var(--muted)]">#{idx + 1}</span>
          <span className="max-w-[200px] truncate">{item.text}</span>
          {onPromoteQueued ? (
            <button
              type="button"
              title="Steer now"
              onClick={() => onPromoteQueued(item.id)}
              className="cursor-pointer text-[var(--muted)] hover:text-[var(--accent)]"
            >
              <ArrowUpRight className="size-3" />
            </button>
          ) : null}
          {onCancelQueued ? (
            <button
              type="button"
              aria-label="Remove queued prompt"
              onClick={() => onCancelQueued(item.id)}
              className="cursor-pointer text-[var(--muted)] hover:text-[var(--fg)]"
            >
              <X className="size-3" />
            </button>
          ) : null}
        </span>
      ))}
    </div>
  )
}

function MonoStackBody({
  queuedPrompts,
  branchEditBanner,
  onPromoteQueued,
  onCancelQueued,
  onCancelBranchEdit,
}: QueueBranchRenderProps) {
  return (
    <div className="flex flex-col gap-0.5 font-mono text-[11px]">
      {branchEditBanner ? (
        <div className="flex h-[26px] items-center justify-between gap-2 text-[var(--fg)]">
          <span className="inline-flex min-w-0 items-center gap-1.5 truncate">
            <GitBranch className="size-3 shrink-0 text-[var(--accent)]" />
            <span className="truncate">branch edit</span>
          </span>
          {onCancelBranchEdit ? (
            <DrawerIconButton aria-label="Cancel branch edit" onClick={onCancelBranchEdit}>
              <X className="size-3" />
            </DrawerIconButton>
          ) : null}
        </div>
      ) : null}
      {queuedPrompts.map((item, idx) => (
        <div key={item.id} className="flex h-[26px] items-center justify-between gap-2">
          <span className="min-w-0 truncate text-[var(--fg)]/88">
            <span className="mr-1.5 text-[var(--muted)]">Q{idx + 1}</span>
            {item.text}
          </span>
          <span className="flex shrink-0 items-center gap-0.5">
            {onPromoteQueued ? (
              <DrawerIconButton
                accentHover
                title="Steer now"
                onClick={() => onPromoteQueued(item.id)}
              >
                <ArrowUpRight className="size-3" />
              </DrawerIconButton>
            ) : null}
            {onCancelQueued ? (
              <DrawerIconButton
                aria-label="Remove queued prompt"
                onClick={() => onCancelQueued(item.id)}
              >
                <X className="size-3" />
              </DrawerIconButton>
            ) : null}
          </span>
        </div>
      ))}
    </div>
  )
}

function MinimalStripBody({
  queuedPrompts,
  branchEditBanner,
  onPromoteQueued,
  onCancelQueued,
  onCancelBranchEdit,
}: QueueBranchRenderProps) {
  const first = queuedPrompts[0]
  return (
    <div className="flex items-center justify-between gap-2 text-[12px]">
      <div className="flex min-w-0 flex-1 items-center gap-2 text-[var(--muted)]">
        {branchEditBanner ? (
          <GitBranch className="size-3.5 shrink-0 text-[var(--accent)]" />
        ) : null}
        {first ? (
          <span className="min-w-0 truncate text-[var(--fg)]/90">
            <span className="mr-1.5 font-mono text-[10.5px] text-[var(--muted)]">Next:</span>
            {first.text}
            {queuedPrompts.length > 1 ? (
              <span className="ml-1.5 font-mono text-[10.5px] text-[var(--muted)]">
                +{queuedPrompts.length - 1}
              </span>
            ) : null}
          </span>
        ) : (
          <span className="truncate text-[var(--fg)]/90">Branching from earlier turn</span>
        )}
      </div>
      <div className="flex shrink-0 items-center gap-0.5">
        {first && onPromoteQueued ? (
          <DrawerPillButton tone="ghost" compact onClick={() => onPromoteQueued(first.id)}>
            <ArrowUpRight className="size-3 text-[var(--accent)]" />
            <span>Steer</span>
          </DrawerPillButton>
        ) : null}
        {first && onCancelQueued ? (
          <DrawerIconButton aria-label="Drop queued prompt" onClick={() => onCancelQueued(first.id)}>
            <X className="size-3" />
          </DrawerIconButton>
        ) : null}
        {!first && branchEditBanner && onCancelBranchEdit ? (
          <DrawerIconButton aria-label="Cancel branch edit" onClick={onCancelBranchEdit}>
            <X className="size-3" />
          </DrawerIconButton>
        ) : null}
      </div>
    </div>
  )
}

const QUEUE_BRANCH_RENDERERS: Readonly<
  Record<QueueBranchDrawerVariant, (props: QueueBranchRenderProps) => ReactNode>
> = {
  drawer_queue_clean: QueueCleanRowsBody,
  drawer_queue_rows: QueueRowsBody,
  drawer_compact_chips: CompactChipsBody,
  drawer_mono_stack: MonoStackBody,
  drawer_minimal_strip: MinimalStripBody,
}

export const QueueBranchPanel = memo(function QueueBranchPanel({
  queuedPrompts = [],
  branchEditBanner = false,
  chatSlot,
  onPromoteQueued,
  onCancelQueued,
  onCancelBranchEdit,
}: {
  queuedPrompts?: readonly QueuedPrompt[]
  branchEditBanner?: boolean
  chatSlot?: ComponentSlots['chat_page']
  onPromoteQueued?: (id: string) => void
  onCancelQueued?: (id: string) => void
  onCancelBranchEdit?: () => void
}) {
  const variant = resolveQueueBranchDrawerVariant(chatSlot?.composer_queue_style)
  const Renderer = QUEUE_BRANCH_RENDERERS[variant]

  if (queuedPrompts.length === 0 && !branchEditBanner) return null

  return (
    <div data-slot="drawer-queue-branch-panel" data-queue-variant={variant} className="px-3.5 pb-2.5 pt-1">
      <Renderer
        queuedPrompts={queuedPrompts}
        branchEditBanner={branchEditBanner}
        onPromoteQueued={onPromoteQueued}
        onCancelQueued={onCancelQueued}
        onCancelBranchEdit={onCancelBranchEdit}
      />
    </div>
  )
})
