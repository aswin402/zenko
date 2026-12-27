/**
 * App-wide Global Preview Sidebar context & provider.
 * Any view (Chat, Zenko Hub, Memory, Knowledge Graph, Dashboard, Markdown links, ZCraft cards)
 * can open `.pdf`, `.pptx`, `.docx`, `.xlsx`, `.csv`, `.md`, code, images, or live `https://`
 * websites inside the shared multi-tab Right Preview Sidebar.
 */
import {
  createContext,
  useCallback,
  useContext,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from 'react'
import type { UiCustomization } from '@/lib/types'
import { resolveComponentChrome } from '@/lib/chrome'
import type { ZCraftCardVariant, ZCraftIconStyle } from '@/components/chat/ZCraftFileIcon'
import type { VideoPlayerStyle } from '@/lib/media-generation'
import {
  DEFAULT_PREVIEW_SIDEBAR_CONFIG,
  createDemo3DPreviewItem,
  createFilePreviewItem,
  createInlineMarkdownPreviewItem,
  createLauncherPreviewItem,
  createWebsitePreviewItem,
  normalizeSafeWebsiteUrl,
  resolvePreviewSidebarConfig,
  websiteHostLabel,
  type GlobalPreviewItem,
  type PreviewLauncherCategory,
  type ResolvedPreviewSidebarConfig,
} from '@/components/preview/types'

export interface GlobalPreviewContextValue {
  openTabs: readonly GlobalPreviewItem[]
  activeItem: GlobalPreviewItem | null
  isOpen: boolean
  openItem: (item: GlobalPreviewItem) => void
  openFile: (
    path: string,
    extra?: Partial<Omit<GlobalPreviewItem, 'id' | 'path'>>,
  ) => void
  openWebsite: (url: string, title?: string) => void
  openMarkdown: (id: string, title: string, content: string) => void
  openLauncher: (category?: PreviewLauncherCategory) => void
  openDemo3D: () => void
  selectTab: (id: string) => void
  closeTab: (id: string) => void
  closeAll: () => void
  navigateWebsiteTab: (id: string, rawUrl: string) => boolean
  previewConfig: ResolvedPreviewSidebarConfig
  cardVariant: ZCraftCardVariant
  iconStyle: ZCraftIconStyle
  videoPlayerStyle: VideoPlayerStyle
  cardChrome: string
  sidebarChrome: string
  sidebarTabsChrome: string
  sidebarToolbarChrome: string
}

const NOOP = () => {}

const DEFAULT_CONTEXT: GlobalPreviewContextValue = {
  openTabs: [],
  activeItem: null,
  isOpen: false,
  openItem: NOOP,
  openFile: NOOP,
  openWebsite: NOOP,
  openMarkdown: NOOP,
  openLauncher: NOOP,
  openDemo3D: NOOP,
  selectTab: NOOP,
  closeTab: NOOP,
  closeAll: NOOP,
  navigateWebsiteTab: () => false,
  previewConfig: DEFAULT_PREVIEW_SIDEBAR_CONFIG,
  cardVariant: 'chatgpt_minimal',
  iconStyle: 'colored',
  videoPlayerStyle: 'floating_pill',
  cardChrome: '',
  sidebarChrome: '',
  sidebarTabsChrome: '',
  sidebarToolbarChrome: '',
}

export const GlobalPreviewContext = createContext<GlobalPreviewContextValue>(DEFAULT_CONTEXT)

export function useGlobalPreview(): GlobalPreviewContextValue {
  return useContext(GlobalPreviewContext)
}

export function GlobalPreviewProvider({
  ui,
  children,
}: {
  ui: UiCustomization | null | undefined
  children: ReactNode
}) {
  const [openTabs, setOpenTabs] = useState<GlobalPreviewItem[]>([])
  const [activeId, setActiveId] = useState<string | null>(null)
  const openTabsRef = useRef<GlobalPreviewItem[]>(openTabs)
  openTabsRef.current = openTabs

  const activeItem = useMemo(
    () => (activeId ? (openTabs.find((t) => t.id === activeId) ?? null) : null),
    [activeId, openTabs],
  )

  const openItem = useCallback((item: GlobalPreviewItem) => {
    setOpenTabs((prev) => {
      const idx = prev.findIndex((t) => t.id === item.id)
      if (idx >= 0) {
        const next = [...prev]
        next[idx] = { ...prev[idx], ...item }
        return next
      }
      return [...prev, item]
    })
    setActiveId(item.id)
  }, [])

  const openFile = useCallback(
    (path: string, extra?: Partial<Omit<GlobalPreviewItem, 'id' | 'path'>>) => {
      if (!path.trim()) return
      openItem(createFilePreviewItem(path, extra))
    },
    [openItem],
  )

  const openWebsite = useCallback(
    (url: string, title?: string) => {
      const item = createWebsitePreviewItem(url, title)
      if (item) openItem(item)
    },
    [openItem],
  )

  const openMarkdown = useCallback(
    (id: string, title: string, content: string) => {
      openItem(createInlineMarkdownPreviewItem(id, title, content))
    },
    [openItem],
  )

  const openLauncher = useCallback(
    (category: PreviewLauncherCategory = 'model3d') => {
      openItem(createLauncherPreviewItem(category))
    },
    [openItem],
  )

  const openDemo3D = useCallback(() => {
    openItem(createDemo3DPreviewItem())
  }, [openItem])

  const selectTab = useCallback((id: string) => {
    setActiveId(id)
  }, [])

  const closeTab = useCallback((id: string) => {
    const prev = openTabsRef.current
    const idx = prev.findIndex((t) => t.id === id)
    if (idx < 0) return
    const next = prev.filter((t) => t.id !== id)
    setOpenTabs(next)
    setActiveId((cur) => {
      if (cur !== id) return cur
      if (next.length === 0) return null
      return next[Math.min(idx, next.length - 1)]?.id ?? null
    })
  }, [])

  const closeAll = useCallback(() => {
    setOpenTabs([])
    setActiveId(null)
  }, [])

  const navigateWebsiteTab = useCallback((id: string, rawUrl: string): boolean => {
    const safeUrl = normalizeSafeWebsiteUrl(rawUrl)
    if (!safeUrl) return false
    const nextId = `web:${safeUrl}`
    setOpenTabs((prev) => {
      const existing = prev.find((t) => t.id === nextId && t.id !== id)
      if (existing) {
        return prev.filter((t) => t.id !== id)
      }
      return prev.map((tab) =>
        tab.id === id
          ? {
              ...tab,
              id: nextId,
              url: safeUrl,
              title: websiteHostLabel(safeUrl),
            }
          : tab,
      )
    })
    setActiveId((cur) => (cur === id ? nextId : cur))
    return true
  }, [])

  const value = useMemo<GlobalPreviewContextValue>(() => {
    const chatSlot = ui?.components.chat_page
    const previewConfig = resolvePreviewSidebarConfig(ui?.components.preview_sidebar)
    return {
      openTabs,
      activeItem,
      isOpen: activeItem !== null,
      openItem,
      openFile,
      openWebsite,
      openMarkdown,
      openLauncher,
      openDemo3D,
      selectTab,
      closeTab,
      closeAll,
      navigateWebsiteTab,
      previewConfig,
      cardVariant: (chatSlot?.chatcn_zcraft_card_variant as ZCraftCardVariant) || 'chatgpt_minimal',
      iconStyle: (chatSlot?.chatcn_zcraft_icon_style as ZCraftIconStyle) || 'colored',
      videoPlayerStyle:
        (chatSlot?.chatcn_video_player_style as VideoPlayerStyle) || 'floating_pill',
      cardChrome: chatSlot ? resolveComponentChrome(chatSlot, 'chatcn_zcraft_card') : '',
      sidebarChrome: chatSlot ? resolveComponentChrome(chatSlot, 'preview_sidebar') : '',
      sidebarTabsChrome: chatSlot ? resolveComponentChrome(chatSlot, 'preview_sidebar_tabs') : '',
      sidebarToolbarChrome: chatSlot
        ? resolveComponentChrome(chatSlot, 'preview_sidebar_toolbar')
        : '',
    }
  }, [
    activeItem,
    closeAll,
    closeTab,
    navigateWebsiteTab,
    openFile,
    openItem,
    openLauncher,
    openDemo3D,
    openMarkdown,
    openTabs,
    openWebsite,
    selectTab,
    ui,
  ])

  return <GlobalPreviewContext.Provider value={value}>{children}</GlobalPreviewContext.Provider>
}
