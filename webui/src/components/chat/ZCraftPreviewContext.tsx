/**
 * Shared Chat-level multi-tab context for opening/switching/closing the right-side
 * Claude-style ZCraft Live Preview Panel from any document card or activity trace.
 */
import { createContext, useContext } from 'react'
import type { ZCraftCardVariant, ZCraftIconStyle } from '@/components/chat/ZCraftFileIcon'

export interface ZCraftQaPayload {
  format: string
  passed: boolean
  score_0_100: number
  unit_count: number
  unit_label: string
  errors?: string[]
  warnings?: string[]
  next_actions?: string[]
}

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

const DEFAULT_CONTEXT: ZCraftPreviewContextValue = {
  openTabs: [],
  activePreview: null,
  openPreview: () => {},
  selectTab: () => {},
  closeTab: () => {},
  closePreview: () => {},
  cardVariant: 'chatgpt_minimal',
  iconStyle: 'colored',
  cardChrome: '',
}

export const ZCraftPreviewContext = createContext<ZCraftPreviewContextValue>(DEFAULT_CONTEXT)

export function useZCraftPreview(): ZCraftPreviewContextValue {
  return useContext(ZCraftPreviewContext)
}
