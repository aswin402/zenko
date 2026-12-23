/**
 * Compatibility bridge forwarding ZCraft Chat card preview calls directly into Zenko's
 * app-wide Global Preview Sidebar (`GlobalPreviewContext`).
 */
import { useCallback, useMemo } from 'react'
import type { ZCraftCardVariant, ZCraftIconStyle } from '@/components/chat/ZCraftFileIcon'
import { useGlobalPreview } from '@/components/preview/GlobalPreviewContext'
import {
  createFilePreviewItem,
  type GlobalPreviewItem,
  type GlobalPreviewQaPayload,
} from '@/components/preview/types'

export type ZCraftQaPayload = GlobalPreviewQaPayload

export interface ZCraftPreviewTarget {
  path: string
  filename: string
  ext: string
  action?: string
  bytes?: number
  pageCount?: number
  unitLabel?: string
  vaultPath?: string
  telemetryPills?: string[]
  embeddedQa?: ZCraftQaPayload | null
}

export interface ZCraftPreviewContextValue {
  openTabs: readonly ZCraftPreviewTarget[]
  activePreview: ZCraftPreviewTarget | null
  openPreview: (target: ZCraftPreviewTarget) => void
  selectTab: (path: string) => void
  closeTab: (path: string) => void
  closePreview: () => void
  cardVariant: ZCraftCardVariant
  iconStyle: ZCraftIconStyle
  cardChrome: string
}

function itemToTarget(item: GlobalPreviewItem): ZCraftPreviewTarget | null {
  if (!item.path) return null
  return {
    path: item.path,
    filename: item.title,
    ext: item.ext,
    action: item.action,
    bytes: item.bytes,
    pageCount: item.pageCount,
    unitLabel: item.unitLabel,
    vaultPath: item.vaultPath,
    telemetryPills: item.telemetryPills,
    embeddedQa: item.embeddedQa ?? null,
  }
}

export function useZCraftPreview(): ZCraftPreviewContextValue {
  const global = useGlobalPreview()

  const openPreview = useCallback(
    (target: ZCraftPreviewTarget) => {
      global.openItem(
        createFilePreviewItem(target.path, {
          title: target.filename,
          ext: target.ext,
          action: target.action,
          bytes: target.bytes,
          pageCount: target.pageCount,
          unitLabel: target.unitLabel,
          vaultPath: target.vaultPath,
          telemetryPills: target.telemetryPills,
          embeddedQa: target.embeddedQa,
        }),
      )
    },
    [global],
  )

  const selectTab = useCallback(
    (path: string) => {
      global.selectTab(`file:${path.trim()}`)
    },
    [global],
  )

  const closeTab = useCallback(
    (path: string) => {
      global.closeTab(`file:${path.trim()}`)
    },
    [global],
  )

  return useMemo(() => {
    const fileTabs = global.openTabs
      .map(itemToTarget)
      .filter((t): t is ZCraftPreviewTarget => t !== null)
    const activePreview = global.activeItem ? itemToTarget(global.activeItem) : null
    return {
      openTabs: fileTabs,
      activePreview,
      openPreview,
      selectTab,
      closeTab,
      closePreview: global.closeAll,
      cardVariant: global.cardVariant,
      iconStyle: global.iconStyle,
      cardChrome: global.cardChrome,
    }
  }, [
    closeTab,
    global.activeItem,
    global.cardChrome,
    global.cardVariant,
    global.closeAll,
    global.iconStyle,
    global.openTabs,
    openPreview,
    selectTab,
  ])
}
