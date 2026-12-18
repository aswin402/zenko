'use client'

import { memo, useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from 'react'
import {
  Check,
  ChevronDown,
  ChevronRight,
  ShieldCheck,
  Terminal,
  X,
} from 'lucide-react'
import { getToolDescriptor } from '@/components/chat/AgentResponseFlow'
import {
  DrawerChoicePill,
  DrawerMetaChip,
  DrawerPillButton,
  resolveDrawerShapeClass,
  resolveDrawerSizeClass,
  resolveDrawerToneClass,
  useDrawerButtonStyle,
} from '@/components/chat/composer-drawer/primitives'
import {
  resolveApprovalDrawerVariant,
  type ApprovalDrawerVariant,
} from '@/components/chat/composer-drawer/registry'
import type { ApprovalRecord, ComponentSlots } from '@/lib/types'
import { cn } from '@/lib/utils'

interface ParsedArgRow {
  readonly key: string
  readonly value: string
}

function parseApprovalArgs(raw: string): ParsedArgRow[] {
  const trimmed = (raw || '').trim()
  if (!trimmed || trimmed[0] !== '{') return []
  try {
    const obj = JSON.parse(trimmed)
    if (!obj || typeof obj !== 'object' || Array.isArray(obj)) return []
    return Object.entries(obj)
      .slice(0, 5)
      .map(([key, val]) => ({
        key,
        value: typeof val === 'string' ? val : JSON.stringify(val),
      }))
  } catch {
    return []
  }
}

function extractPrimaryPreview(item: ApprovalRecord, rows: readonly ParsedArgRow[]): string {
  const preferred = rows.find((r) =>
    r.key === 'command' || r.key === 'path' || r.key === 'url' || r.key === 'query',
  )
  if (preferred) return preferred.value
  if (rows[0]) return `${rows[0].key}: ${rows[0].value}`
  return item.args_preview || item.tool_name
}

interface ApprovalRenderProps {
  item: ApprovalRecord
  verb: string
  ToolIcon: ReturnType<typeof getToolDescriptor>['icon']
  primaryPreview: string
  argsRows: readonly ParsedArgRow[]
  busy: boolean
  onDecide: (decision: 'approve' | 'deny' | 'always_allow') => void
}

function HoldToAllowPill({
  destructive,
  disabled,
  label,
  onConfirm,
}: {
  destructive: boolean
  disabled: boolean
  label: string
  onConfirm: () => void
}) {
  const btnCfg = useDrawerButtonStyle()
  const [progress, setProgress] = useState(0)
  const rafRef = useRef<number | null>(null)
  const startRef = useRef<number>(0)
  const HOLD_MS = 600

  const cancel = useCallback(() => {
    if (rafRef.current !== null) {
      cancelAnimationFrame(rafRef.current)
      rafRef.current = null
    }
    setProgress(0)
  }, [])

  useEffect(() => cancel, [cancel])

  const startHold = useCallback(() => {
    if (disabled) return
    if (!destructive) {
      onConfirm()
      return
    }
    cancel()
    startRef.current = performance.now()
    const tick = (now: number) => {
      const pct = Math.min(100, ((now - startRef.current) / HOLD_MS) * 100)
      setProgress(pct)
      if (pct >= 100) {
        rafRef.current = null
        setProgress(0)
        onConfirm()
        return
      }
      rafRef.current = requestAnimationFrame(tick)
    }
    rafRef.current = requestAnimationFrame(tick)
  }, [cancel, destructive, disabled, onConfirm])

  return (
    <button
      type="button"
      disabled={disabled}
      onPointerDown={startHold}
      onPointerUp={cancel}
      onPointerLeave={cancel}
      onPointerCancel={cancel}
      onKeyDown={(e) => {
        if ((e.key === 'Enter' || e.key === ' ') && !disabled) {
          e.preventDefault()
          onConfirm()
        }
      }}
      data-drawer-btn-shape={btnCfg.shape}
      data-drawer-btn-style={btnCfg.style}
      data-drawer-btn-size={btnCfg.size}
      className={cn(
        'relative inline-flex shrink-0 cursor-pointer items-center justify-center gap-1.5 overflow-hidden font-medium whitespace-nowrap select-none transition-colors disabled:cursor-not-allowed',
        resolveDrawerShapeClass(btnCfg.shape),
        resolveDrawerSizeClass(btnCfg.size, false),
        resolveDrawerToneClass(btnCfg.style, 'primary'),
      )}
    >
      {destructive && progress > 0 ? (
        <span
          aria-hidden="true"
          className="pointer-events-none absolute inset-y-0 left-0 bg-[color-mix(in_srgb,currentColor_20%,transparent)]"
          style={{ width: `${progress}%` }}
        />
      ) : null}
      <Check className="relative z-10 size-3" />
      <span className="relative z-10">{destructive ? 'Hold to allow' : label}</span>
    </button>
  )
}

function MinimalApprovalBody({ item, verb, ToolIcon, primaryPreview, busy, onDecide }: ApprovalRenderProps) {
  return (
    <div className="flex flex-wrap items-center justify-between gap-2.5">
      <div className="flex min-w-0 flex-1 items-center gap-2">
        <ToolIcon className="size-3.5 shrink-0 text-[var(--accent)]" />
        <span className="shrink-0 text-[12px] font-medium text-[var(--fg)]">{verb}</span>
        <span className="min-w-0 truncate font-mono text-[11px] text-[var(--muted)]">
          {primaryPreview}
        </span>
        {item.risk === 'dangerous' ? (
          <DrawerMetaChip accent>
            <span>destructive</span>
          </DrawerMetaChip>
        ) : null}
      </div>

      <div className="flex shrink-0 items-center gap-1">
        <DrawerPillButton tone="ghost" disabled={busy} onClick={() => onDecide('deny')}>
          <X className="size-3" />
          <span>Deny</span>
        </DrawerPillButton>
        <DrawerPillButton tone="subtle" disabled={busy} onClick={() => onDecide('always_allow')}>
          <ShieldCheck className="size-3 text-[var(--accent)]" />
          <span>Always</span>
        </DrawerPillButton>
        <DrawerPillButton tone="primary" disabled={busy} onClick={() => onDecide('approve')}>
          <Check className="size-3" />
          <span>Allow</span>
        </DrawerPillButton>
      </div>
    </div>
  )
}

function ScopeAuditApprovalBody({
  item,
  verb,
  ToolIcon,
  primaryPreview,
  argsRows,
  busy,
  onDecide,
  divided = true,
}: ApprovalRenderProps & { divided?: boolean }) {
  return (
    <div className="flex flex-col gap-2">
      <div className="flex items-center justify-between gap-2">
        <div className="flex min-w-0 items-center gap-2">
          <ToolIcon className="size-3.5 shrink-0 text-[var(--accent)]" />
          <span className="truncate text-[12px] font-medium text-[var(--fg)]">{verb}</span>
          <DrawerMetaChip>{item.tool_name}</DrawerMetaChip>
        </div>
        {item.risk === 'dangerous' ? (
          <DrawerMetaChip accent>
            <span>destructive</span>
          </DrawerMetaChip>
        ) : null}
      </div>

      {argsRows.length > 0 ? (
        <div
          className={cn(
            'pl-5',
            divided ? 'divide-y divide-[var(--border)]/40' : 'flex flex-col gap-0.5',
          )}
        >
          {argsRows.map((row) => (
            <div key={row.key} className="flex items-baseline gap-2.5 py-1 text-[11px]">
              <span className="w-20 shrink-0 truncate font-mono text-[var(--muted)]">{row.key}</span>
              <span className="min-w-0 flex-1 truncate font-mono text-[var(--fg)]/88">
                {row.value}
              </span>
            </div>
          ))}
        </div>
      ) : (
        <p className="truncate pl-5 font-mono text-[11px] text-[var(--muted)]">{primaryPreview}</p>
      )}

      <div className="flex items-center justify-end gap-1 pt-0.5">
        <DrawerPillButton tone="ghost" disabled={busy} onClick={() => onDecide('deny')}>
          <X className="size-3" />
          <span>Deny</span>
        </DrawerPillButton>
        <DrawerPillButton tone="subtle" disabled={busy} onClick={() => onDecide('always_allow')}>
          <ShieldCheck className="size-3 text-[var(--accent)]" />
          <span>Always</span>
        </DrawerPillButton>
        <DrawerPillButton tone="primary" disabled={busy} onClick={() => onDecide('approve')}>
          <Check className="size-3" />
          <span>Allow</span>
        </DrawerPillButton>
      </div>
    </div>
  )
}

function ScopeCleanApprovalBody(props: ApprovalRenderProps) {
  return <ScopeAuditApprovalBody {...props} divided={false} />
}

function HoldConfirmApprovalBody({
  item,
  verb,
  ToolIcon,
  primaryPreview,
  busy,
  onDecide,
}: ApprovalRenderProps) {
  const [rememberTool, setRememberTool] = useState(false)
  const destructive = item.risk === 'dangerous'

  return (
    <div className="flex flex-col gap-2">
      <div className="flex min-w-0 items-center gap-2">
        <ToolIcon className="size-3.5 shrink-0 text-[var(--accent)]" />
        <span className="shrink-0 text-[12px] font-medium text-[var(--fg)]">{verb}</span>
        <span className="min-w-0 truncate font-mono text-[11px] text-[var(--muted)]">
          {primaryPreview}
        </span>
      </div>

      <div className="flex flex-wrap items-center justify-between gap-2">
        {!destructive ? (
          <DrawerChoicePill
            selected={rememberTool}
            onClick={() => setRememberTool((v) => !v)}
            className="h-6 px-2 text-[11px]"
          >
            {rememberTool ? (
              <Check className="size-3 text-[var(--accent)]" />
            ) : (
              <ShieldCheck className="size-3" />
            )}
            <span>Always trust {item.tool_name}</span>
          </DrawerChoicePill>
        ) : (
          <DrawerMetaChip accent>
            <span>hold to confirm</span>
          </DrawerMetaChip>
        )}

        <div className="flex items-center gap-1">
          <DrawerPillButton tone="ghost" disabled={busy} onClick={() => onDecide('deny')}>
            <X className="size-3" />
            <span>Deny</span>
          </DrawerPillButton>
          <HoldToAllowPill
            destructive={destructive}
            disabled={busy}
            label={rememberTool ? 'Trust & allow' : 'Allow'}
            onConfirm={() => onDecide(rememberTool && !destructive ? 'always_allow' : 'approve')}
          />
        </div>
      </div>
    </div>
  )
}

function KeycapBarApprovalBody({
  item,
  verb,
  ToolIcon,
  primaryPreview,
  busy,
  onDecide,
}: ApprovalRenderProps) {
  const [showRaw, setShowRaw] = useState(false)

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (busy || e.metaKey || e.ctrlKey || e.altKey) return
      const target = e.target as HTMLElement | null
      const tag = target?.tagName?.toLowerCase()
      if (tag === 'input' || tag === 'textarea' || target?.isContentEditable) return
      const key = e.key.toLowerCase()
      if (key === 'y') {
        e.preventDefault()
        onDecide('approve')
      } else if (key === 'a') {
        e.preventDefault()
        onDecide('always_allow')
      } else if (key === 'n') {
        e.preventDefault()
        onDecide('deny')
      }
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [busy, onDecide])

  return (
    <div className="flex flex-col gap-2">
      <div className="flex items-center justify-between gap-2">
        <div className="flex min-w-0 flex-1 items-center gap-2">
          <ToolIcon className="size-3.5 shrink-0 text-[var(--accent)]" />
          <span className="shrink-0 text-[12px] font-medium text-[var(--fg)]">{verb}</span>
          <span className="min-w-0 truncate font-mono text-[11px] text-[var(--muted)]">
            {primaryPreview}
          </span>
        </div>
        {item.args_preview ? (
          <DrawerPillButton tone="ghost" compact onClick={() => setShowRaw((v) => !v)}>
            {showRaw ? <ChevronDown className="size-3" /> : <ChevronRight className="size-3" />}
            <span>Args</span>
          </DrawerPillButton>
        ) : null}
      </div>

      {showRaw && item.args_preview ? (
        <pre className="max-h-24 overflow-y-auto whitespace-pre-wrap break-all border-l-2 border-[var(--border)] pl-2.5 font-mono text-[10.5px] text-[var(--muted)]">
          {item.args_preview}
        </pre>
      ) : null}

      <div className="flex flex-wrap items-center justify-end gap-1">
        <DrawerPillButton tone="ghost" disabled={busy} onClick={() => onDecide('deny')}>
          <X className="size-3" />
          <span>Deny</span>
          <kbd className="rounded-full border border-[var(--border)] px-1 font-mono text-[9px] text-[var(--muted)]">
            N
          </kbd>
        </DrawerPillButton>
        <DrawerPillButton tone="subtle" disabled={busy} onClick={() => onDecide('always_allow')}>
          <ShieldCheck className="size-3 text-[var(--accent)]" />
          <span>Always</span>
          <kbd className="rounded-full border border-[var(--border)] px-1 font-mono text-[9px] text-[var(--muted)]">
            A
          </kbd>
        </DrawerPillButton>
        <DrawerPillButton tone="primary" disabled={busy} onClick={() => onDecide('approve')}>
          <Check className="size-3" />
          <span>Allow</span>
          <kbd className="rounded-full border border-[color-mix(in_srgb,currentColor_25%,transparent)] bg-[color-mix(in_srgb,currentColor_12%,transparent)] px-1 font-mono text-[9px]">
            Y
          </kbd>
        </DrawerPillButton>
      </div>
    </div>
  )
}

function CompactMonoApprovalBody({ item, primaryPreview, busy, onDecide }: ApprovalRenderProps) {
  return (
    <div className="flex flex-wrap items-center justify-between gap-2 font-mono text-[11px]">
      <div className="flex min-w-0 flex-1 items-center gap-1.5">
        <Terminal className="size-3 shrink-0 text-[var(--accent)]" />
        <span className="shrink-0 font-medium text-[var(--fg)]">{item.tool_name}</span>
        <span className="min-w-0 truncate text-[var(--muted)]">{primaryPreview}</span>
      </div>
      <div className="flex shrink-0 items-center gap-1">
        <DrawerPillButton tone="ghost" compact disabled={busy} onClick={() => onDecide('deny')}>
          <X className="size-2.5" />
          <span>deny</span>
        </DrawerPillButton>
        <DrawerPillButton tone="subtle" compact disabled={busy} onClick={() => onDecide('always_allow')}>
          <ShieldCheck className="size-2.5 text-[var(--accent)]" />
          <span>always</span>
        </DrawerPillButton>
        <DrawerPillButton tone="primary" compact disabled={busy} onClick={() => onDecide('approve')}>
          <Check className="size-2.5" />
          <span>allow</span>
        </DrawerPillButton>
      </div>
    </div>
  )
}

const APPROVAL_VARIANT_RENDERERS: Readonly<
  Record<ApprovalDrawerVariant, (props: ApprovalRenderProps) => ReactNode>
> = {
  drawer_minimal: MinimalApprovalBody,
  drawer_scope_clean: ScopeCleanApprovalBody,
  drawer_scope_audit: ScopeAuditApprovalBody,
  drawer_hold_confirm: HoldConfirmApprovalBody,
  drawer_keycap_bar: KeycapBarApprovalBody,
  drawer_compact_mono: CompactMonoApprovalBody,
}

export const ApprovalPanel = memo(function ApprovalPanel({
  approvals,
  chatSlot,
  onResolve,
}: {
  approvals: readonly ApprovalRecord[]
  chatSlot?: ComponentSlots['chat_page']
  onResolve?: (id: string, decision: 'approve' | 'deny' | 'always_allow') => void | Promise<void>
}) {
  const [busyId, setBusyId] = useState<string | null>(null)
  const item = approvals[0]
  const variant = resolveApprovalDrawerVariant(chatSlot?.approval_style)
  const Renderer = APPROVAL_VARIANT_RENDERERS[variant]

  const argsRows = useMemo(
    () => (item ? parseApprovalArgs(item.args_preview) : []),
    [item],
  )

  const handleDecide = useCallback(
    async (decision: 'approve' | 'deny' | 'always_allow') => {
      if (!item || !onResolve || busyId === item.id) return
      setBusyId(item.id)
      try {
        await onResolve(item.id, decision)
      } finally {
        setBusyId((cur) => (cur === item.id ? null : cur))
      }
    },
    [busyId, item, onResolve],
  )

  if (!item) return null
  const desc = getToolDescriptor(item.tool_name)
  const primaryPreview = extractPrimaryPreview(item, argsRows)

  return (
    <div
      data-slot="drawer-approval-panel"
      data-approval-variant={variant}
      className={cn('px-3.5 pb-2.5 pt-1')}
    >
      <Renderer
        item={item}
        verb={desc.verb}
        ToolIcon={desc.icon}
        primaryPreview={primaryPreview}
        argsRows={argsRows}
        busy={busyId === item.id}
        onDecide={(d) => void handleDecide(d)}
      />
      {approvals.length > 1 ? (
        <div className="mt-1.5 flex items-center justify-end font-mono text-[10px] text-[var(--muted)]">
          +{approvals.length - 1} more waiting
        </div>
      ) : null}
    </div>
  )
})
