'use client'

import { memo, useCallback, useEffect, useMemo, useState, type ReactNode } from 'react'
import {
  Check,
  ChevronDown,
  ChevronRight,
  Clock,
  Copy,
  Play,
  RotateCcw,
  X,
} from 'lucide-react'
import {
  DrawerIconButton,
  DrawerMetaChip,
  DrawerPillButton,
} from '@/components/chat/composer-drawer/primitives'
import {
  classifyDrawerErrorKind,
  resolveRecoveryDrawerVariant,
  type LiveTurnErrorState,
  type RecoveryDrawerVariant,
  type StoppedRunState,
} from '@/components/chat/composer-drawer/registry'
import type { ComponentSlots } from '@/lib/types'
import { cn } from '@/lib/utils'

/**
 * Deterministic numeric scan for "resets in Ns" / "retry in Ns" hints (zero regex).
 */
function extractCooldownSeconds(text: string): number | null {
  const lower = text.toLowerCase()
  const anchors = ['resets in ', 'retry in ', 'retry after ', 'wait ']
  for (const anchor of anchors) {
    const idx = lower.indexOf(anchor)
    if (idx === -1) continue
    let pos = idx + anchor.length
    while (pos < lower.length && lower[pos] === ' ') pos++
    let numStr = ''
    while (pos < lower.length && lower[pos] >= '0' && lower[pos] <= '9') {
      numStr += lower[pos]
      pos++
    }
    if (numStr.length > 0) {
      const val = Number(numStr)
      if (Number.isFinite(val) && val > 0 && val <= 600) return val
    }
  }
  return null
}

function buildCompactReason(detail: string): string {
  const trimmed = (detail || '').trim()
  if (!trimmed) return ''
  const msgIdx = trimmed.indexOf('"message":"')
  if (msgIdx !== -1) {
    const start = msgIdx + '"message":"'.length
    const end = trimmed.indexOf('"', start)
    if (end > start) return trimmed.slice(start, end)
  }
  return trimmed.length > 140 ? `${trimmed.slice(0, 140)}…` : trimmed
}

interface RecoveryRenderModel {
  readonly mode: 'error' | 'stopped'
  readonly kind: 'rate_limit' | 'safety' | 'generic' | 'stopped'
  readonly summary: string
  readonly rawDetail: string
  readonly retrying: boolean
  readonly countdownSec: number | null
  readonly primaryLabel: string
  readonly onPrimary?: () => void
  readonly onDismiss?: () => void
}

function RecoveryBarBody({ model }: { model: RecoveryRenderModel }) {
  return (
    <div className="flex flex-wrap items-center justify-between gap-2.5">
      <div className="flex min-w-0 flex-1 items-center gap-2">
        <span className="min-w-0 truncate text-[12px] text-[var(--fg)]/90">
          {model.summary || 'Interrupted before completion'}
        </span>
        {model.countdownSec !== null && model.countdownSec > 0 ? (
          <DrawerMetaChip accent>
            <Clock className="size-2.5" />
            <span>{model.countdownSec}s</span>
          </DrawerMetaChip>
        ) : null}
      </div>

      <div className="flex shrink-0 items-center gap-1">
        {model.onPrimary ? (
          <DrawerPillButton tone="primary" disabled={model.retrying} onClick={model.onPrimary}>
            {model.mode === 'stopped' ? (
              <Play className="size-3" />
            ) : (
              <RotateCcw className={cn('size-3', model.retrying && 'animate-spin')} />
            )}
            <span>{model.retrying ? 'Retrying…' : model.primaryLabel}</span>
          </DrawerPillButton>
        ) : null}
        {model.onDismiss ? (
          <DrawerIconButton
            aria-label={model.mode === 'stopped' ? 'Discard stopped run' : 'Dismiss error'}
            onClick={model.onDismiss}
          >
            <X className="size-3.5" />
          </DrawerIconButton>
        ) : null}
      </div>
    </div>
  )
}

function DiagnosticRecoveryBody({ model }: { model: RecoveryRenderModel }) {
  const [openRaw, setOpenRaw] = useState(false)
  const [copied, setCopied] = useState(false)

  const handleCopy = useCallback(() => {
    const payload = model.rawDetail || model.summary
    if (!payload || !navigator.clipboard) return
    void navigator.clipboard.writeText(payload).then(() => {
      setCopied(true)
      window.setTimeout(() => setCopied(false), 1600)
    })
  }, [model.rawDetail, model.summary])

  return (
    <div className="flex flex-col gap-2">
      <div className="flex items-center justify-between gap-2">
        <div className="flex min-w-0 flex-1 items-center gap-2">
          <span className="min-w-0 truncate text-[12px] text-[var(--fg)]/90">
            {model.summary || 'Interrupted before completion'}
          </span>
          {model.countdownSec !== null && model.countdownSec > 0 ? (
            <DrawerMetaChip accent>
              <Clock className="size-2.5" />
              <span>{model.countdownSec}s</span>
            </DrawerMetaChip>
          ) : null}
        </div>
        {model.rawDetail ? (
          <DrawerPillButton tone="ghost" compact onClick={() => setOpenRaw((v) => !v)}>
            {openRaw ? <ChevronDown className="size-3" /> : <ChevronRight className="size-3" />}
            <span>Log</span>
          </DrawerPillButton>
        ) : null}
      </div>

      {openRaw && model.rawDetail ? (
        <pre className="max-h-24 overflow-y-auto whitespace-pre-wrap break-all border-l-2 border-[var(--border)] pl-2.5 font-mono text-[10.5px] leading-relaxed text-[var(--muted)]">
          {model.rawDetail}
        </pre>
      ) : null}

      <div className="flex items-center justify-between gap-2">
        <DrawerPillButton tone="ghost" compact onClick={handleCopy}>
          {copied ? <Check className="size-3 text-[var(--accent)]" /> : <Copy className="size-3" />}
          <span>{copied ? 'Copied' : 'Copy'}</span>
        </DrawerPillButton>

        <div className="flex items-center gap-1">
          {model.onPrimary ? (
            <DrawerPillButton tone="primary" disabled={model.retrying} onClick={model.onPrimary}>
              {model.mode === 'stopped' ? (
                <Play className="size-3" />
              ) : (
                <RotateCcw className={cn('size-3', model.retrying && 'animate-spin')} />
              )}
              <span>{model.retrying ? 'Retrying…' : model.primaryLabel}</span>
            </DrawerPillButton>
          ) : null}
          {model.onDismiss ? (
            <DrawerIconButton
              aria-label={model.mode === 'stopped' ? 'Discard' : 'Dismiss'}
              onClick={model.onDismiss}
            >
              <X className="size-3.5" />
            </DrawerIconButton>
          ) : null}
        </div>
      </div>
    </div>
  )
}

function MinimalStripRecoveryBody({ model }: { model: RecoveryRenderModel }) {
  return (
    <div className="flex items-center justify-between gap-2 text-[11.5px]">
      <span className="min-w-0 flex-1 truncate text-[var(--muted)]">
        {model.summary || 'Turn paused'}
      </span>
      <div className="flex shrink-0 items-center gap-1">
        {model.onPrimary ? (
          <DrawerPillButton
            tone="ghost"
            compact
            disabled={model.retrying}
            onClick={model.onPrimary}
            className="text-[var(--accent)]"
          >
            {model.mode === 'stopped' ? (
              <Play className="size-3" />
            ) : (
              <RotateCcw className={cn('size-3', model.retrying && 'animate-spin')} />
            )}
            <span>{model.retrying ? 'Retrying…' : model.primaryLabel}</span>
          </DrawerPillButton>
        ) : null}
        {model.onDismiss ? (
          <DrawerIconButton aria-label="Dismiss" onClick={model.onDismiss}>
            <X className="size-3" />
          </DrawerIconButton>
        ) : null}
      </div>
    </div>
  )
}

function AccentRailRecoveryBody({ model }: { model: RecoveryRenderModel }) {
  return (
    <div className="border-l-2 border-[var(--accent)] pl-3">
      <RecoveryBarBody model={model} />
    </div>
  )
}

const RECOVERY_VARIANT_RENDERERS: Readonly<
  Record<RecoveryDrawerVariant, (props: { model: RecoveryRenderModel }) => ReactNode>
> = {
  drawer_recovery_bar: RecoveryBarBody,
  drawer_diagnostic: DiagnosticRecoveryBody,
  drawer_minimal_strip: MinimalStripRecoveryBody,
  drawer_accent_rail: AccentRailRecoveryBody,
}

export const RecoveryPanel = memo(function RecoveryPanel({
  liveTurnError,
  stoppedRun,
  chatSlot,
  onRetryTurn,
  onDismissTurnError,
  onContinueStopped,
  onDiscardStopped,
}: {
  liveTurnError?: LiveTurnErrorState | null
  stoppedRun?: StoppedRunState | null
  activeModel?: string
  chatSlot?: ComponentSlots['chat_page']
  onRetryTurn?: () => void
  onDismissTurnError?: () => void
  onSwitchModel?: () => void
  onContinueStopped?: () => void
  onDiscardStopped?: () => void
}) {
  const variant = resolveRecoveryDrawerVariant(chatSlot?.chatcn_error_state_variant)
  const Renderer = RECOVERY_VARIANT_RENDERERS[variant]

  const initialCooldown = useMemo(() => {
    if (!liveTurnError) return null
    return extractCooldownSeconds(`${liveTurnError.title} ${liveTurnError.detail}`)
  }, [liveTurnError])

  const [countdown, setCountdown] = useState<number | null>(initialCooldown)

  useEffect(() => {
    setCountdown(initialCooldown)
  }, [initialCooldown])

  useEffect(() => {
    if (countdown === null || countdown <= 0) return
    const timer = window.setInterval(() => {
      setCountdown((cur) => (cur !== null && cur > 0 ? cur - 1 : 0))
    }, 1000)
    return () => window.clearInterval(timer)
  }, [countdown !== null && countdown > 0])

  const model: RecoveryRenderModel | null = useMemo(() => {
    if (liveTurnError) {
      const kind = classifyDrawerErrorKind(liveTurnError)
      return {
        mode: 'error',
        kind,
        summary: buildCompactReason(liveTurnError.detail) || liveTurnError.title,
        rawDetail: liveTurnError.detail,
        retrying: Boolean(liveTurnError.retrying),
        countdownSec: countdown,
        primaryLabel: 'Retry',
        onPrimary: onRetryTurn,
        onDismiss: onDismissTurnError,
      }
    }
    if (stoppedRun) {
      return {
        mode: 'stopped',
        kind: 'stopped',
        summary:
          stoppedRun.reason ||
          (stoppedRun.words.length > 0
            ? `Paused after ${stoppedRun.words.length} words`
            : 'Paused by user'),
        rawDetail: stoppedRun.reason,
        retrying: false,
        countdownSec: null,
        primaryLabel: 'Continue',
        onPrimary: onContinueStopped,
        onDismiss: onDiscardStopped,
      }
    }
    return null
  }, [
    countdown,
    liveTurnError,
    onContinueStopped,
    onDiscardStopped,
    onDismissTurnError,
    onRetryTurn,
    stoppedRun,
  ])

  if (!model) return null

  return (
    <div data-slot="drawer-recovery-panel" data-recovery-variant={variant} className="px-3.5 pb-2.5 pt-1">
      <Renderer model={model} />
    </div>
  )
})
