import { useEffect, useMemo, useRef, useState } from 'react'
import { AnimatePresence, motion, useReducedMotion } from 'motion/react'
import {
  ArrowLeft,
  ArrowRight,
  Bookmark,
  Check,
  ChevronDown,
  ChevronRight,
  Columns2,
  Download,
  Eye,
  LayoutGrid,
  Monitor,
  Palette,
  PanelLeftOpen,
  PanelTop,
  Pause,
  Play,
  Plus,
  RotateCcw,
  Search,
  Sliders,
  Smartphone,
  Sparkles,
  Upload,
  X,
} from 'lucide-react'
import {
  api,
  DEFAULT_COMPONENT_SLOTS,
  getByPath,
  normalizeUiCustomization,
  setByPath,
} from '@/lib/api'
import { EASE_OUT } from '@/lib/ease'
import { ICON_PACK_META_MAP } from '@/lib/icon-packs'
import type {
  ActiveView,
  ChatUiStylePreset,
  ColorTokens,
  ModelInfo,
  ProviderDescriptor,
  StudioCategory,
  StudioControl,
  StudioSubComponent,
  ThemePresetMeta,
  UiCustomization,
  UiProfile,
  ZModeDescriptor,
} from '@/lib/types'
import { cn } from '@/lib/utils'
import { CUSTOMIZABLE_ICON_OPTIONS, ZenkoIcon } from '@/components/beui/ZenkoIcon'
import { BouncyAccordion } from '@/components/motion/bouncy-accordion'
import { SmoothCaretInput } from '@/components/skiperui/smooth-caret'
import {
  ColorPicker,
  ColorPickerArea,
  ColorPickerChannels,
  ColorPickerContent,
  ColorPickerEyeDropper,
  ColorPickerHexInput,
  ColorPickerHue,
  ColorPickerPreset,
  ColorPickerPresets,
  ColorPickerTrigger,
} from '@/components/motion/color-picker'
import {
  ColorSelector,
  ColorSelectorItem,
  ColorSelectorLabel,
  ColorSelectorList,
} from '@/components/motion/color-selector'
import { InlineSlider } from '@/components/motion/range-slider-inline'
import { ThemeToggle } from '@/components/motion/theme-toggle'
import { CompactScrollArea } from '@/components/ui/CompactScrollArea'
import { CustomFontStudio } from '@/components/ui/CustomFontStudio'
import { ThemeSelector } from '@/components/ui/ThemeSelector'
import { ZenkoTooltip } from '@/components/ui/Tooltip'
import { ZenkoSelect } from '@/components/ui/ZenkoSelect'
import { StudioOptionThumbnail } from '@/components/views/StudioOptionThumbnail'
import {
  ANIMATED_PREVIEW_KEYS,
  GALLERY_CONTROL_CONFIG,
  LiveVariantPreview,
} from '@/components/views/StudioAnimatedPreviews'
import { renderStudioPreview } from '@/components/views/StudioPreviews'
import { VariantPreviewCard } from '@/components/views/VariantPreviewCard'

const CURATED_ACCENT_SWATCHES: ReadonlyArray<{ id: string; label: string; color: string }> = [
  { id: '#ea5829', label: 'Zenko Vermilion', color: '#ea5829' },
  { id: '#ff5a26', label: 'OLED Flame', color: '#ff5a26' },
  { id: '#f59e0b', label: 'Amber Forge', color: '#f59e0b' },
  { id: '#10b981', label: 'Emerald Term', color: '#10b981' },
  { id: '#06b6d4', label: 'Arctic Cyan', color: '#06b6d4' },
  { id: '#818cf8', label: 'Midnight Indigo', color: '#818cf8' },
  { id: '#a855f7', label: 'Ultraviolet', color: '#a855f7' },
  { id: '#e11d48', label: 'Crimson Noir', color: '#e11d48' },
  { id: '#e4e4e7', label: 'Obsidian Mono', color: '#e4e4e7' },
]

interface CustomColorSlot {
  key: keyof ColorTokens
  label: string
  hint: string
  syncPrimaryAccent?: boolean
  presets: string[]
}

const CUSTOM_COLOR_SLOTS: ReadonlyArray<CustomColorSlot> = [
  {
    key: 'accent',
    label: 'Accent (10%)',
    hint: 'Primary buttons, active indicators & scrollbars',
    syncPrimaryAccent: true,
    presets: ['#ea5829', '#ff5a26', '#f59e0b', '#10b981', '#06b6d4', '#818cf8', '#e11d48'],
  },
  {
    key: 'background',
    label: 'Canvas Background (60%)',
    hint: 'Main matte workspace background',
    presets: ['#0a0a0b', '#000000', '#0e0c0a', '#0a0c14', '#fafafa', '#f7f5f0'],
  },
  {
    key: 'surface',
    label: 'Secondary Surface (30%)',
    hint: 'Sidebars, docks & popovers',
    presets: ['#0f0f11', '#08080a', '#15120f', '#0f121d', '#f1f1f4', '#ede9e0'],
  },
  {
    key: 'card',
    label: 'Card Surface',
    hint: 'Elevated cards, pills & bubbles',
    presets: ['#141417', '#0e0e11', '#1c1814', '#141826', '#ffffff', '#f5f5f7'],
  },
  {
    key: 'border',
    label: 'Hairline Border',
    hint: 'Subtle structural dividers',
    presets: ['#222227', '#1e1e24', '#2e2721', '#242a40', '#e2e2e7', '#dfdad0'],
  },
  {
    key: 'foreground',
    label: 'Primary Text',
    hint: 'Headings & editorial prose',
    presets: ['#f5f5f6', '#ffffff', '#f8f4ef', '#f1f5f9', '#0b0b0d', '#1c1917'],
  },
  {
    key: 'muted',
    label: 'Muted Text',
    hint: 'Metadata, hints & timestamps',
    presets: ['#8a8a93', '#8e8e97', '#9d9287', '#8c96b0', '#6b6b76', '#64748b'],
  },
  {
    key: 'destructive',
    label: 'Destructive',
    hint: 'Errors, deny actions & delete warnings',
    presets: ['#ef4444', '#dc2626', '#e11d48', '#f43f5e'],
  },
]

const DEFAULT_UI_BASELINE: Record<string, any> = {
  buttons: { style: 'solid', shape: 'rounded', size: 'default', motion: 'subtle_lift' },
  icons: { pack: 'lucide', stroke_width: 1.75, style: 'outline', size_px: 16, overrides: {} },
  surface: {
    card_style: 'minimal_top',
    card_border_style: 'inherit',
    card_bg_style: 'inherit',
    bg_pattern: 'clean',
    radius_px: 10,
    border_contrast: 'normal',
    scrollbar_style: 'accent_thin',
    scroll_indicator: 'none',
    input_caret_style: 'skiper106_smooth',
    tabs_variant: 'pill',
    accordion_style: 'bouncy',
    alert_style: 'beui_alert',
    command_palette_style: 'default',
    toast_style: 'default',
    toast_position: 'top_center',
    link_hover_style: 'zenko_underline',
    modal_style: 'center_morph',
    popover_style: 'gooey',
    element_chrome: 'minimal',
    table_style: 'borderless',
    tooltip_style: 'accent_edge',
    tooltip_shape: 'pill',
    tooltip_motion: 'spring',
    show_hover_hints: true,
  },
  typography: { ui_font: 'plus_jakarta', mono_font: 'jetbrains_mono', base_size_px: 14 },
  layout: {
    density: 'balanced',
    sidebar_mode: 'fixed',
    chat_layout: 'editorial',
    show_inspector: false,
  },
  motion: {
    preset: 'snappy',
    orb_style: 'liquid_halo',
    theme_transition: 'circle-blur',
    theme_toggle_icon: 'default',
    smooth_scroll: true,
  },
  widgets: {
    show_thinking: true,
    show_cost_badges: true,
    show_timestamps: false,
    show_line_numbers: true,
    show_shortcut_hints: true,
  },
  components: DEFAULT_COMPONENT_SLOTS,
}

type NavNode =
  | { kind: 'global_theme' }
  | { kind: 'component'; categoryId: string; subId: string }

type GroupedSubEntry =
  | { kind: 'leaf'; sub: StudioSubComponent }
  | { kind: 'group'; name: string; items: StudioSubComponent[] }

type HoverPreviewState =
  | { kind: 'option'; path: string; value: string; label: string }
  | { kind: 'chat_preset'; preset: ChatUiStylePreset }
  | null

function buildCategoryHierarchy(subs: readonly StudioSubComponent[]): GroupedSubEntry[] {
  const out: GroupedSubEntry[] = []
  const groupBuckets = new Map<string, StudioSubComponent[]>()

  for (const sub of subs) {
    const grp = (sub.group || '').trim()
    if (!grp) {
      out.push({ kind: 'leaf', sub })
      continue
    }
    let bucket = groupBuckets.get(grp)
    if (!bucket) {
      bucket = []
      groupBuckets.set(grp, bucket)
      out.push({ kind: 'group', name: grp, items: bucket })
    }
    bucket.push(sub)
  }
  return out
}

function resolveTargetNode(
  schema: readonly StudioCategory[],
  target: { categoryId: string; subId: string },
): NavNode {
  const exactCat = schema.find((c) => c.id === target.categoryId)
  if (exactCat && exactCat.sub_components.some((s) => s.id === target.subId)) {
    return { kind: 'component', categoryId: exactCat.id, subId: target.subId }
  }
  // Fallback lookup by subId across all categories (keeps legacy deep links working cleanly)
  for (const cat of schema) {
    if (cat.sub_components.some((s) => s.id === target.subId)) {
      return { kind: 'component', categoryId: cat.id, subId: target.subId }
    }
  }
  if (exactCat && exactCat.sub_components[0]) {
    return { kind: 'component', categoryId: exactCat.id, subId: exactCat.sub_components[0].id }
  }
  return { kind: 'global_theme' }
}

function isControlModified(ui: UiCustomization, ctrl: StudioControl): boolean {
  if (ctrl.kind === 'icon_overrides') {
    return Object.keys(ui.icons.overrides || {}).length > 0
  }
  const cur = getByPath(ui, ctrl.path)
  const base = getByPath(DEFAULT_UI_BASELINE, ctrl.path)
  if (base === undefined || cur === undefined) return false
  return String(cur) !== String(base)
}

/**
 * Full-page Hierarchical Appearance & Component Studio.
 * - Strict 60/30/10 global theme & typography discipline (zero per-component color/font overrides)
 * - Sticky split-pane or top-pinned Live Preview Stage with Hover-to-Preview & Compare Variants matrix
 * - Visual mini-thumbnails on every Cards option card
 * - Prebuilt Chat UI Styles gallery + Saved Profiles & JSON Export/Import
 */
export function AppearanceStudio({
  ui,
  presets,
  chatUiPresets = [],
  profiles = [],
  studioSchema,
  providers,
  zmodes = [],
  configuredProviders,
  models,
  activeProvider,
  activeModel,
  initialTarget,
  onConsumeInitialTarget,
  onPatchUi,
  onReplaceUi,
  onApplyChatPreset,
  onProfilesChanged,
  onSelectPreset,
  onTestToast,
  onBackToChat,
}: {
  ui: UiCustomization
  presets: ThemePresetMeta[]
  chatUiPresets?: ChatUiStylePreset[]
  profiles?: UiProfile[]
  studioSchema: StudioCategory[]
  providers: ProviderDescriptor[]
  zmodes?: ZModeDescriptor[]
  configuredProviders: Record<string, boolean>
  models: ModelInfo[]
  activeProvider: string
  activeModel: string
  initialTarget?: { categoryId: string; subId: string } | null
  onConsumeInitialTarget?: () => void
  onPatchUi: (mutator: (draft: UiCustomization) => void) => void
  onReplaceUi?: (next: UiCustomization) => void
  onApplyChatPreset?: (preset: ChatUiStylePreset) => void
  onProfilesChanged?: (next: UiProfile[]) => void
  onSelectPreset: (presetId: string, mode?: 'dark' | 'light') => void
  onTestToast?: (msg: string, kind?: 'info' | 'success' | 'error') => void
  onBackToChat: () => void
}) {
  const reduce = useReducedMotion() ?? false
  const [selected, setSelected] = useState<NavNode>(() =>
    initialTarget ? resolveTargetNode(studioSchema, initialTarget) : { kind: 'global_theme' },
  )
  const [openAccordionId, setOpenAccordionId] = useState<string | null>(() => {
    if (initialTarget) {
      const node = resolveTargetNode(studioSchema, initialTarget)
      if (node.kind === 'component') return node.categoryId
    }
    return studioSchema[0]?.id ?? null
  })
  const [expandedCategories, setExpandedCategories] = useState<Record<string, boolean>>(() =>
    Object.fromEntries(
      studioSchema.map((cat, idx) => [
        cat.id,
        initialTarget ? cat.id === initialTarget.categoryId : idx === 0,
      ]),
    ),
  )

  useEffect(() => {
    if (!initialTarget) return
    const node = resolveTargetNode(studioSchema, initialTarget)
    setSelected(node)
    if (node.kind === 'component') {
      setOpenAccordionId(node.categoryId)
      setExpandedCategories((prev) => ({ ...prev, [node.categoryId]: true }))
    }
    onConsumeInitialTarget?.()
  }, [initialTarget, studioSchema, onConsumeInitialTarget])

  const [expandedGroups, setExpandedGroups] = useState<Record<string, boolean>>({
    'chat_page::Prebuilt Chat Styles': true,
    'chat_page::Canvas, Welcome & Header': true,
    'chat_page::Messages & Identity': true,
    'chat_page::Agent Activity & Execution Chain': true,
    'chat_page::Responses & Embedded Elements': true,
    'chat_input::Shell, Borders & Motion': true,
    'chat_input::Controls & Meters': true,
    'navigation::Left Sidebar': true,
    'navigation::Right Floating Dock': true,
    'foundation::Surfaces, Borders & Backgrounds': true,
    'foundation::Global Typography': true,
    'foundation::Icons & Buttons': true,
    'foundation::Overlays, Feedback & Motion': true,
    'workspace_views::Dashboard': true,
    'workspace_views::Knowledge Graph': true,
    'workspace_views::Automation, Agents & Integrations': true,
    'zenko_browser::Window & Chrome': true,
  })

  const [mobileNavOpen, setMobileNavOpen] = useState(false)
  const [previewPrompt, setPreviewPrompt] = useState('Inspect workspace architecture and run tests')
  const [previewDockView, setPreviewDockView] = useState<ActiveView>('chat')
  const [previewTab, setPreviewTab] = useState('overview')
  const [previewAlertOpen, setPreviewAlertOpen] = useState(true)
  const [searchQuery, setSearchQuery] = useState('')
  const [highlightedPath, setHighlightedPath] = useState<string | null>(null)
  const [hoverPreview, setHoverPreview] = useState<HoverPreviewState>(null)
  const [stageLayout, setStageLayout] = useState<'split' | 'stacked'>('split')
  const [previewViewport, setPreviewViewport] = useState<'desktop' | 'mobile'>('desktop')
  const [compareMode, setCompareMode] = useState(false)
  const [animPlaying, setAnimPlaying] = useState<boolean>(true)
  const [animReplayTick, setAnimReplayTick] = useState(0)
  const [showGalleryStage, setShowGalleryStage] = useState<boolean>(false)
  const [profilesOpen, setProfilesOpen] = useState(false)
  const [newProfileName, setNewProfileName] = useState('')
  const [savingProfile, setSavingProfile] = useState(false)
  const searchInputRef = useRef<HTMLInputElement>(null)
  const importFileRef = useRef<HTMLInputElement>(null)

  // Clear hover preview, compare mode & optional gallery stage when navigating to another page
  useEffect(() => {
    setHoverPreview(null)
    setCompareMode(false)
    setShowGalleryStage(false)
  }, [selected])

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === '/' && !e.metaKey && !e.ctrlKey && !e.altKey) {
        const tag = (e.target as HTMLElement | null)?.tagName
        if (tag !== 'INPUT' && tag !== 'TEXTAREA' && !(e.target as HTMLElement | null)?.isContentEditable) {
          e.preventDefault()
          searchInputRef.current?.focus()
        }
      } else if (e.key === 'Escape' && document.activeElement === searchInputRef.current) {
        setSearchQuery('')
        searchInputRef.current?.blur()
      }
    }
    window.addEventListener('keydown', onKeyDown)
    return () => window.removeEventListener('keydown', onKeyDown)
  }, [])

  useEffect(() => {
    if (!highlightedPath) return
    const timer = window.setTimeout(() => {
      const el = document.querySelector<HTMLElement>(
        `[data-studio-control="${CSS.escape(highlightedPath)}"]`,
      )
      el?.scrollIntoView({ behavior: 'smooth', block: 'center' })
    }, 80)
    const clear = window.setTimeout(() => setHighlightedPath(null), 2200)
    return () => {
      window.clearTimeout(timer)
      window.clearTimeout(clear)
    }
  }, [highlightedPath, selected])

  // Construct effective UI for Live Preview (applies hovered option or hovered Chat Preset transiently!)
  const previewUi = useMemo<UiCustomization>(() => {
    if (!hoverPreview) return ui
    const clone: UiCustomization = structuredClone(ui)
    if (hoverPreview.kind === 'option') {
      setByPath(clone, hoverPreview.path, hoverPreview.value)
    } else if (hoverPreview.kind === 'chat_preset') {
      for (const entry of hoverPreview.preset.entries) {
        setByPath(clone, entry.path, entry.value)
      }
      for (const toggle of hoverPreview.preset.toggles) {
        setByPath(clone, toggle.path, toggle.value)
      }
    }
    return clone
  }, [ui, hoverPreview])

  // Compute modified indicators per sub-component and category
  const modifiedMaps = useMemo(() => {
    const subMod = new Set<string>()
    const catMod = new Set<string>()
    for (const cat of studioSchema) {
      for (const sub of cat.sub_components) {
        if (sub.controls.some((c) => isControlModified(ui, c))) {
          subMod.add(`${cat.id}::${sub.id}`)
          catMod.add(cat.id)
        }
      }
    }
    return { subMod, catMod }
  }, [studioSchema, ui])

  const searchResults = useMemo(() => {
    const q = searchQuery.trim().toLowerCase()
    if (!q) return []
    const tokens = q.split(' ').flatMap((part) => part.split('\t')).filter(Boolean)
    const matchesAll = (haystack: string) => tokens.every((t) => haystack.includes(t))

    interface StudioSearchHit {
      key: string
      node: NavNode
      title: string
      breadcrumb: string
      matchedHint: string
      controlPath?: string
      score: number
    }

    const hits: StudioSearchHit[] = []

    const globalKeywords = [
      'color themes',
      'preset',
      'dark mode',
      'light mode',
      'custom palette studio',
      'accent color',
      ...presets.map((p) => `${p.label} ${p.id}`),
    ]
      .join(' ')
      .toLowerCase()

    if (matchesAll(globalKeywords)) {
      const matchedPreset = presets.find((p) => p.label.toLowerCase().includes(q))
      hits.push({
        key: 'global_theme',
        node: { kind: 'global_theme' },
        title: 'Color Themes & 60/30/10 Palette',
        breadcrumb: 'Global Theme',
        matchedHint: matchedPreset ? `Preset: ${matchedPreset.label}` : 'Presets & Custom Palette',
        score: 100,
      })
    }

    for (const p of chatUiPresets) {
      const hay = `${p.label} ${p.tagline} ${p.description} ${p.execution_flow_mode}`.toLowerCase()
      if (matchesAll(hay)) {
        hits.push({
          key: `chat_preset::${p.id}`,
          node: { kind: 'component', categoryId: 'chat_page', subId: 'chat_style_presets' },
          title: p.label,
          breadcrumb: 'Chat Page / Prebuilt Chat Styles',
          matchedHint: p.tagline,
          score: 96,
        })
      }
    }

    for (const cat of studioSchema) {
      for (const sub of cat.sub_components) {
        const subBread = `${cat.label}${sub.group ? ` / ${sub.group}` : ''}`
        const subHay = `${cat.label} ${sub.group || ''} ${sub.label} ${sub.description}`.toLowerCase()
        let bestControl: { label: string; path: string; score: number } | null = null

        for (const ctrl of sub.controls) {
          const ctrlHay = `${ctrl.label} ${ctrl.description} ${ctrl.path}`.toLowerCase()
          const matchedOpt = ctrl.options.find((opt) =>
            matchesAll(`${ctrlHay} ${opt.label} ${opt.hint} ${opt.value}`.toLowerCase()),
          )
          if (matchesAll(ctrlHay)) {
            const sc = ctrl.label.toLowerCase().includes(q) ? 90 : 75
            if (!bestControl || sc > bestControl.score) {
              bestControl = { label: ctrl.label, path: ctrl.path, score: sc }
            }
          } else if (matchedOpt) {
            const sc = matchedOpt.label.toLowerCase().includes(q) ? 85 : 65
            if (!bestControl || sc > bestControl.score) {
              bestControl = {
                label: `${ctrl.label} → ${matchedOpt.label}`,
                path: ctrl.path,
                score: sc,
              }
            }
          }
        }

        if (bestControl || matchesAll(subHay)) {
          const baseScore = sub.label.toLowerCase().includes(q)
            ? 95
            : bestControl
              ? bestControl.score
              : 60
          hits.push({
            key: `${cat.id}::${sub.id}`,
            node: { kind: 'component', categoryId: cat.id, subId: sub.id },
            title: sub.label,
            breadcrumb: subBread,
            matchedHint: bestControl ? bestControl.label : sub.description,
            controlPath: bestControl?.path,
            score: baseScore,
          })
        }
      }
    }

    return hits.sort((a, b) => b.score - a.score).slice(0, 18)
  }, [searchQuery, studioSchema, presets, chatUiPresets])

  const activeMode: 'dark' | 'light' = ui.mode === 'light' ? 'light' : 'dark'
  const themeTransition = ui.motion.theme_transition || 'circle-blur'

  const flatPages = useMemo<NavNode[]>(() => {
    const pages: NavNode[] = [{ kind: 'global_theme' }]
    for (const cat of studioSchema) {
      for (const sub of cat.sub_components) {
        pages.push({ kind: 'component', categoryId: cat.id, subId: sub.id })
      }
    }
    return pages
  }, [studioSchema])

  const currentIdx = flatPages.findIndex((p) => {
    if (p.kind !== selected.kind) return false
    if (p.kind === 'component' && selected.kind === 'component') {
      return p.categoryId === selected.categoryId && p.subId === selected.subId
    }
    return true
  })

  const selectSubComponent = (catId: string, sub: StudioSubComponent) => {
    setSelected({ kind: 'component', categoryId: catId, subId: sub.id })
    setOpenAccordionId(catId)
    setExpandedCategories((prev) => ({ ...prev, [catId]: true }))
    if (sub.group) {
      setExpandedGroups((prev) => ({ ...prev, [`${catId}::${sub.group}`]: true }))
    }
    setMobileNavOpen(false)
  }

  const goStep = (delta: number) => {
    if (flatPages.length === 0) return
    const next = flatPages[(currentIdx + delta + flatPages.length) % flatPages.length]
    setSelected(next)
    if (next.kind === 'component') {
      const cat = studioSchema.find((c) => c.id === next.categoryId)
      const sub = cat?.sub_components.find((s) => s.id === next.subId)
      if (cat && sub) selectSubComponent(cat.id, sub)
    }
  }

  const activeCategory =
    selected.kind === 'component'
      ? studioSchema.find((c) => c.id === selected.categoryId) || studioSchema[0]
      : null
  const activeSub =
    selected.kind === 'component' && activeCategory
      ? activeCategory.sub_components.find((s) => s.id === selected.subId) ||
        activeCategory.sub_components[0]
      : null

  const primaryCompareControl = useMemo(
    () => activeSub?.controls.find((c) => c.kind === 'cards' && c.options.length > 1) ?? null,
    [activeSub],
  )

  const gallerySplit = useMemo(() => {
    if (!activeSub || activeSub.id === 'chat_style_presets') {
      return { galleryControls: [] as StudioControl[], toolbarControls: [] as StudioControl[] }
    }
    const galleryControls: StudioControl[] = []
    const toolbarControls: StudioControl[] = []
    for (const ctrl of activeSub.controls) {
      if (ctrl.kind === 'cards' && GALLERY_CONTROL_CONFIG[ctrl.path]) {
        galleryControls.push(ctrl)
      } else {
        toolbarControls.push(ctrl)
      }
    }
    return { galleryControls, toolbarControls }
  }, [activeSub])

  const isGalleryPage = gallerySplit.galleryControls.length > 0

  const pageHasAnimation = useMemo(() => {
    if (!activeSub) return false
    if (ANIMATED_PREVIEW_KEYS.has(activeSub.preview)) return true
    return activeSub.controls.some((c) => Boolean(GALLERY_CONTROL_CONFIG[c.path]?.animated))
  }, [activeSub])

  const activeSubHasModifications = useMemo(
    () => Boolean(activeSub && activeSub.controls.some((c) => isControlModified(ui, c))),
    [activeSub, ui],
  )

  const resetActivePage = () => {
    if (!activeSub) return
    onPatchUi((draft) => {
      for (const ctrl of activeSub.controls) {
        if (ctrl.kind === 'icon_overrides') {
          draft.icons.overrides = {}
          continue
        }
        const defVal = getByPath(DEFAULT_UI_BASELINE, ctrl.path)
        if (defVal !== undefined) {
          setByPath(draft, ctrl.path, structuredClone(defVal))
        }
      }
    })
    onTestToast?.(`Reset "${activeSub.label}" to defaults`, 'info')
  }

  const handleSaveProfile = async () => {
    const clean = newProfileName.trim()
    if (!clean || savingProfile) return
    setSavingProfile(true)
    try {
      const created = await api<UiProfile>('/api/ui/profiles', {
        method: 'POST',
        body: JSON.stringify({ name: clean, config: ui }),
      })
      onProfilesChanged?.([...profiles.filter((p) => p.id !== created.id), created])
      setNewProfileName('')
      onTestToast?.(`Saved profile "${created.name}"`, 'success')
    } catch (e: any) {
      onTestToast?.(e?.message || 'Failed to save profile', 'error')
    } finally {
      setSavingProfile(false)
    }
  }

  const handleActivateProfile = async (profile: UiProfile) => {
    try {
      const activated = await api<UiProfile>(
        `/api/ui/profiles/${encodeURIComponent(profile.id)}/activate`,
        { method: 'POST' },
      )
      if (activated?.config) {
        onReplaceUi?.(activated.config)
        onProfilesChanged?.(
          profiles.map((p) => ({ ...p, is_active: p.id === activated.id })),
        )
        onTestToast?.(`Activated "${activated.name}"`, 'success')
      }
    } catch (e: any) {
      onTestToast?.(e?.message || 'Failed to activate profile', 'error')
    }
  }

  const handleExportJson = () => {
    const blob = new Blob([JSON.stringify(ui, null, 2)], { type: 'application/json' })
    const url = URL.createObjectURL(blob)
    const a = document.createElement('a')
    a.href = url
    a.download = `zenko-ui-${ui.preset_id || 'custom'}.json`
    a.click()
    URL.revokeObjectURL(url)
    onTestToast?.('Exported UI configuration JSON', 'success')
  }

  const handleImportJson = async (file: File) => {
    try {
      const raw = await file.text()
      const parsed = JSON.parse(raw)
      if (!parsed || typeof parsed !== 'object' || !parsed.colors || !parsed.components) {
        throw new Error('Invalid Zenko UI configuration file')
      }
      const normalized = normalizeUiCustomization(parsed as UiCustomization)
      onReplaceUi?.(normalized)
      onTestToast?.('Imported UI configuration cleanly', 'success')
    } catch (e: any) {
      onTestToast?.(e?.message || 'Could not import JSON file', 'error')
    }
  }

  const previewAnimKey = useMemo(() => {
    if (!activeCategory || !activeSub) return 'global'
    return `${activeCategory.id}::${activeSub.id}`
  }, [activeCategory, activeSub])

  const toggleMode = () => {
    onSelectPreset(ui.preset_id || 'zenko_vermilion', activeMode === 'light' ? 'dark' : 'light')
  }

  const applyColorToken = (slot: CustomColorSlot, hex: string) => {
    onPatchUi((draft) => {
      draft.colors[slot.key] = hex
      if (slot.syncPrimaryAccent) {
        draft.colors.primary = hex
        draft.colors.accent = hex
      }
    })
  }

  const applyCardOption = (ctrlPath: string, optValue: string) => {
    setHoverPreview(null)
    onPatchUi((draft) => {
      setByPath(draft, ctrlPath, optValue)
      if (ctrlPath === 'typography.ui_font') draft.typography.custom_ui_font = ''
      if (ctrlPath === 'typography.mono_font') draft.typography.custom_mono_font = ''
      if (ctrlPath === 'components.dashboard.recap_style' && draft.components.dashboard) {
        draft.components.dashboard.show_recap_card = true
      }
      if (
        ctrlPath === 'components.dashboard.widget_kit' &&
        (optValue === 'motion_brew' || optValue === 'hybrid') &&
        draft.components.dashboard
      ) {
        draft.components.dashboard.show_recap_card = true
        draft.components.dashboard.show_quota_gauges = true
      }
      if (ctrlPath === 'components.browser.beam_style' && draft.components.browser) {
        draft.components.browser.beam_enabled = optValue !== 'none'
      }
      if (ctrlPath === 'components.browser.cursor_style' && draft.components.browser) {
        draft.components.browser.cursor_enabled = true
      }
    })
  }

  const renderVariantGalleryControl = (ctrl: StudioControl) => {
    const meta = GALLERY_CONTROL_CONFIG[ctrl.path]
    const currentVal = String(getByPath(ui, ctrl.path) ?? '')
    const defaultVal = String(getByPath(DEFAULT_UI_BASELINE, ctrl.path) ?? '')
    const isHighlighted = highlightedPath === ctrl.path
    const modified = isControlModified(ui, ctrl)
    const gridCls =
      meta?.cols === 3
        ? 'grid-cols-1 sm:grid-cols-2 lg:grid-cols-3'
        : 'grid-cols-1 lg:grid-cols-2'

    return (
      <section
        key={ctrl.path}
        data-studio-control={ctrl.path}
        className={cn(
          'flex flex-col gap-3 rounded-2xl transition-shadow',
          isHighlighted && 'ring-1 ring-[var(--accent)] ring-offset-4 ring-offset-[var(--bg)]',
        )}
      >
        <div className="flex flex-wrap items-baseline justify-between gap-2">
          <div>
            <div className="flex items-center gap-2 text-[13.5px] font-semibold text-[var(--fg)]">
              <span>{ctrl.label}</span>
              {modified && (
                <span
                  title="Customized from default"
                  className="h-1.5 w-1.5 rounded-full bg-[var(--accent)]"
                />
              )}
            </div>
            <p className="text-[11.5px] text-[var(--muted)]">{ctrl.description}</p>
          </div>
          <span className="shrink-0 font-mono text-[10px] text-[var(--muted)]/80">
            {ctrl.options.length} variants
          </span>
        </div>

        <div className={cn('grid gap-3.5', gridCls)} onMouseLeave={() => setHoverPreview(null)}>
          {ctrl.options.map((opt) => (
            <VariantPreviewCard
              key={opt.value}
              title={opt.label}
              description={opt.hint}
              selected={currentVal === opt.value}
              isDefault={defaultVal === opt.value}
              animated={Boolean(meta?.animated)}
              tall={Boolean(meta?.tall)}
              onSelect={() => applyCardOption(ctrl.path, opt.value)}
              onHoverStart={() =>
                setHoverPreview({
                  kind: 'option',
                  path: ctrl.path,
                  value: opt.value,
                  label: opt.label,
                })
              }
              onHoverEnd={() => setHoverPreview(null)}
            >
              <LiveVariantPreview
                path={ctrl.path}
                value={opt.value}
                ui={ui}
                activeModel={activeModel}
                activeMode={activeMode}
                playing={animPlaying}
                replayTick={animReplayTick}
              />
            </VariantPreviewCard>
          ))}
        </div>
      </section>
    )
  }

  const renderCompactToolbarControl = (ctrl: StudioControl) => {
    const currentVal = getByPath(ui, ctrl.path)
    const isHighlighted = highlightedPath === ctrl.path

    if (ctrl.kind === 'toggle') {
      const checked = Boolean(currentVal)
      return (
        <label
          key={ctrl.path}
          data-studio-control={ctrl.path}
          className={cn(
            'inline-flex cursor-pointer items-center gap-2 rounded-full border border-[var(--border)] bg-[var(--bg)] px-3 py-1.5 text-[11.5px] text-[var(--fg)] transition-colors hover:border-[var(--border-strong)]',
            isHighlighted && 'ring-1 ring-[var(--accent)]',
          )}
          title={ctrl.description}
        >
          <span className="font-medium">{ctrl.label}</span>
          <button
            type="button"
            role="switch"
            aria-checked={checked}
            onClick={() => onPatchUi((draft) => setByPath(draft, ctrl.path, !checked))}
            className="relative inline-flex h-4.5 w-8 shrink-0 cursor-pointer items-center rounded-full border transition-colors"
            style={{
              backgroundColor: checked ? 'var(--accent)' : 'var(--surface)',
              borderColor: checked ? 'var(--accent)' : 'var(--border)',
            }}
          >
            <span
              className={cn(
                'inline-block h-3 w-3 rounded-full bg-white shadow-xs transition-transform',
                checked ? 'translate-x-4' : 'translate-x-0.5',
              )}
            />
          </button>
        </label>
      )
    }

    if (ctrl.kind === 'cards') {
      return (
        <div
          key={ctrl.path}
          data-studio-control={ctrl.path}
          className={cn(
            'flex flex-wrap items-center gap-1.5 rounded-xl border border-[var(--border)]/80 bg-[var(--bg)] px-2.5 py-1.5',
            isHighlighted && 'ring-1 ring-[var(--accent)]',
          )}
        >
          <span className="pr-1 font-mono text-[10px] uppercase tracking-wider text-[var(--muted)]">
            {ctrl.label}
          </span>
          <div className="flex flex-wrap items-center gap-1">
            {ctrl.options.map((opt) => {
              const active = String(currentVal) === opt.value
              return (
                <button
                  key={opt.value}
                  type="button"
                  onClick={() => applyCardOption(ctrl.path, opt.value)}
                  className={cn(
                    'cursor-pointer rounded-full px-2.5 py-0.5 text-[11px] transition-colors',
                    active
                      ? 'bg-[var(--accent)] font-medium text-[var(--primary-fg)]'
                      : 'text-[var(--muted)] hover:bg-[var(--card)] hover:text-[var(--fg)]',
                  )}
                  title={opt.hint}
                >
                  {opt.label}
                </button>
              )
            })}
          </div>
        </div>
      )
    }

    if (ctrl.kind === 'range') {
      const numVal = Number(currentVal ?? ctrl.min ?? 0)
      const step = ctrl.step ?? 1
      return (
        <div
          key={ctrl.path}
          data-studio-control={ctrl.path}
          className={cn(
            'min-w-[220px] flex-1',
            isHighlighted && 'ring-1 ring-[var(--accent)] rounded-xl',
          )}
        >
          <InlineSlider
            label={ctrl.label}
            min={ctrl.min ?? 0}
            max={ctrl.max ?? 24}
            step={step}
            value={numVal}
            format={(v) =>
              `${Number.isInteger(step) ? Math.round(v) : step < 0.1 ? v.toFixed(2) : v.toFixed(1)}${ctrl.unit}`
            }
            onValueChange={(v) =>
              onPatchUi((draft) =>
                setByPath(
                  draft,
                  ctrl.path,
                  Number.isInteger(step)
                    ? Math.round(v)
                    : Number(v.toFixed(step < 0.1 ? 2 : 1)),
                ),
              )
            }
            className="border border-[var(--border)] bg-[var(--bg)]"
          />
        </div>
      )
    }

    return renderControl(ctrl)
  }

  const renderControl = (ctrl: StudioControl) => {
    const currentVal = getByPath(ui, ctrl.path)
    const isHighlighted = highlightedPath === ctrl.path
    const modified = isControlModified(ui, ctrl)

    if (ctrl.kind === 'cards') {
      const isIconPackOption = ctrl.path === 'icons.pack'

      const gridCols =
        stageLayout === 'split'
          ? 'grid-cols-2 sm:grid-cols-2 lg:grid-cols-3'
          : 'grid-cols-2 sm:grid-cols-3 lg:grid-cols-4'

      return (
        <div
          key={ctrl.path}
          data-studio-control={ctrl.path}
          className={cn(
            'flex flex-col gap-2.5 rounded-2xl transition-shadow',
            isHighlighted && 'ring-1 ring-[var(--accent)] ring-offset-4 ring-offset-[var(--bg)]',
          )}
        >
          <div className="flex items-start justify-between gap-2">
            <div>
              <div className="flex items-center gap-2 text-[13px] font-semibold text-[var(--fg)]">
                <span>{ctrl.label}</span>
                {modified && (
                  <span
                    title="Customized from default"
                    className="h-1.5 w-1.5 rounded-full bg-[var(--accent)]"
                  />
                )}
              </div>
              <div className="text-[11.5px] text-[var(--muted)]">{ctrl.description}</div>
            </div>
            <span className="shrink-0 font-mono text-[10px] text-[var(--muted)]/80">
              {ctrl.options.length} variants
            </span>
          </div>

          <div
            className={cn('grid gap-2', gridCols)}
            onMouseLeave={() => setHoverPreview(null)}
          >
            {ctrl.options.map((opt) => {
              const isSelected = String(currentVal) === opt.value
              const packMeta = isIconPackOption ? ICON_PACK_META_MAP[opt.value] : undefined

              return (
                <button
                  key={opt.value}
                  type="button"
                  onMouseEnter={() =>
                    setHoverPreview({
                      kind: 'option',
                      path: ctrl.path,
                      value: opt.value,
                      label: opt.label,
                    })
                  }
                  onFocus={() =>
                    setHoverPreview({
                      kind: 'option',
                      path: ctrl.path,
                      value: opt.value,
                      label: opt.label,
                    })
                  }
                  onClick={() => applyCardOption(ctrl.path, opt.value)}
                  className={cn(
                    'group flex cursor-pointer flex-col gap-2 rounded-xl p-2.5 text-left transition-all',
                    isSelected
                      ? 'border border-[var(--accent)] bg-[color-mix(in_srgb,var(--accent)_9%,var(--card))] text-[var(--fg)]'
                      : 'z-card-item text-[var(--fg)]/85 hover:border-[var(--fg)]/25 hover:text-[var(--fg)]',
                  )}
                >
                  <StudioOptionThumbnail path={ctrl.path} value={opt.value} ui={ui} />

                  <div className="flex items-center justify-between gap-1.5">
                    <span className="truncate text-[12px] font-semibold">{opt.label}</span>
                    <div className="flex shrink-0 items-center gap-1">
                      {packMeta?.animated && !isSelected && (
                        <span className="rounded-full bg-[color-mix(in_srgb,var(--accent)_12%,transparent)] px-1.5 py-px font-mono text-[9px] text-[var(--accent)]">
                          anim
                        </span>
                      )}
                      {isSelected && (
                        <span
                          className="flex h-4 w-4 shrink-0 items-center justify-center rounded-full text-[var(--primary-fg)]"
                          style={{ backgroundColor: 'var(--accent)' }}
                        >
                          <Check size={9.5} strokeWidth={2.8} />
                        </span>
                      )}
                    </div>
                  </div>
                  <span className="line-clamp-2 text-[10.5px] leading-snug text-[var(--muted)]">
                    {opt.hint}
                  </span>
                </button>
              )
            })}
          </div>
        </div>
      )
    }

    if (ctrl.kind === 'toggle') {
      const checked = Boolean(currentVal)
      return (
        <div
          key={ctrl.path}
          data-studio-control={ctrl.path}
          className={cn(
            'z-card-item flex items-center justify-between gap-4 px-4 py-3',
            isHighlighted && 'ring-1 ring-[var(--accent)] ring-offset-2 ring-offset-[var(--bg)]',
          )}
        >
          <div>
            <div className="flex items-center gap-2 text-[13px] font-medium text-[var(--fg)]">
              <span>{ctrl.label}</span>
              {modified && <span className="h-1.5 w-1.5 rounded-full bg-[var(--accent)]" />}
            </div>
            <div className="text-[11.5px] text-[var(--muted)]">{ctrl.description}</div>
          </div>
          <button
            type="button"
            role="switch"
            aria-checked={checked}
            onClick={() => onPatchUi((draft) => setByPath(draft, ctrl.path, !checked))}
            className="relative inline-flex h-6 w-11 shrink-0 cursor-pointer items-center rounded-full border transition-colors"
            style={{
              backgroundColor: checked ? 'var(--accent)' : 'var(--bg)',
              borderColor: checked ? 'var(--accent)' : 'var(--border)',
            }}
          >
            <span
              className={cn(
                'inline-block h-4 w-4 rounded-full bg-white shadow-xs transition-transform',
                checked ? 'translate-x-5.5' : 'translate-x-1',
              )}
            />
          </button>
        </div>
      )
    }

    if (ctrl.kind === 'range') {
      const numVal = Number(currentVal ?? ctrl.min ?? 0)
      const step = ctrl.step ?? 1
      return (
        <div
          key={ctrl.path}
          data-studio-control={ctrl.path}
          className={cn(
            'z-card-item flex flex-col gap-2 p-3.5',
            isHighlighted && 'ring-1 ring-[var(--accent)] ring-offset-2 ring-offset-[var(--bg)]',
          )}
        >
          <div className="text-[11.5px] text-[var(--muted)]">{ctrl.description}</div>
          <InlineSlider
            label={ctrl.label}
            min={ctrl.min ?? 0}
            max={ctrl.max ?? 24}
            step={step}
            value={numVal}
            format={(v) =>
              `${Number.isInteger(step) ? Math.round(v) : step < 0.1 ? v.toFixed(2) : v.toFixed(1)}${ctrl.unit}`
            }
            onValueChange={(v) =>
              onPatchUi((draft) =>
                setByPath(
                  draft,
                  ctrl.path,
                  Number.isInteger(step)
                    ? Math.round(v)
                    : Number(v.toFixed(step < 0.1 ? 2 : 1)),
                ),
              )
            }
            className="border border-[var(--border)] bg-[var(--surface)]"
          />
        </div>
      )
    }

    if (ctrl.kind === 'icon_overrides') {
      const iconOptions = CUSTOMIZABLE_ICON_OPTIONS.map((opt) => ({
        value: opt,
        label: opt,
        icon: <ZenkoIcon slot={opt} icons={{ ...ui.icons, overrides: {} }} size={14} />,
      }))
      return (
        <div key={ctrl.path} className="flex flex-col gap-2.5">
          <div>
            <div className="text-[13px] font-semibold text-[var(--fg)]">{ctrl.label}</div>
            <div className="text-[11.5px] text-[var(--muted)]">{ctrl.description}</div>
          </div>
          <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
            {(['grid', 'chat', 'terminal', 'palette'] as const).map((slot) => (
              <div
                key={slot}
                className="z-card-item flex flex-col gap-1.5 p-3 text-[11.5px] text-[var(--muted)]"
              >
                <span className="flex items-center gap-1.5 font-medium capitalize text-[var(--fg)]">
                  <ZenkoIcon slot={slot} icons={ui.icons} size={14} /> {slot} slot
                </span>
                <ZenkoSelect
                  mono
                  ariaLabel={`${slot} icon slot override`}
                  value={ui.icons.overrides?.[slot] || slot}
                  options={iconOptions}
                  onChange={(nextVal) =>
                    onPatchUi((c) => {
                      c.icons.overrides = { ...(c.icons.overrides || {}), [slot]: nextVal }
                    })
                  }
                />
              </div>
            ))}
          </div>
        </div>
      )
    }

    return null
  }

  const renderPreviewCard = () => {
    if (!activeCategory || !activeSub) return null

    const previewContext = {
      ui: previewUi,
      providers,
      zmodes,
      configuredProviders,
      models,
      activeProvider,
      activeModel,
      activeMode,
      toggleMode,
      previewPrompt,
      setPreviewPrompt,
      previewDockView,
      setPreviewDockView,
      previewTab,
      setPreviewTab,
      previewAlertOpen,
      setPreviewAlertOpen,
      onTestToast,
    }

    return (
      <div className="relative flex flex-col overflow-hidden rounded-2xl border border-[var(--border)] bg-[var(--bg)]">
        {/* Live Preview Stage Toolbar */}
        <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border)]/75 bg-[var(--surface)]/55 px-3.5 py-2 font-mono text-[10.5px] text-[var(--muted)]">
          <div className="flex min-w-0 items-center gap-2">
            <span className="h-1.5 w-1.5 shrink-0 rounded-full bg-[var(--accent)]" />
            <span className="truncate font-medium text-[var(--fg)]/88">
              {hoverPreview
                ? hoverPreview.kind === 'chat_preset'
                  ? `Previewing: ${hoverPreview.preset.label}`
                  : `Previewing: ${hoverPreview.label}`
                : `Live · ${activeSub.label}`}
            </span>
          </div>

          <div className="flex shrink-0 items-center gap-1">
            {primaryCompareControl && (
              <ZenkoTooltip label="Compare all variants side by side" side="bottom">
                <button
                  type="button"
                  onClick={() => setCompareMode((v) => !v)}
                  className={cn(
                    'inline-flex h-6 cursor-pointer items-center gap-1 rounded-md border px-2 text-[10px] transition-colors',
                    compareMode
                      ? 'border-[var(--accent)] bg-[var(--accent)]/12 text-[var(--accent)]'
                      : 'border-[var(--border)] bg-[var(--surface)] text-[var(--muted)] hover:text-[var(--fg)]',
                  )}
                >
                  <LayoutGrid size={11} />
                  <span>{compareMode ? 'Single' : 'Compare'}</span>
                </button>
              </ZenkoTooltip>
            )}

            <ZenkoTooltip
              label={previewViewport === 'desktop' ? 'Switch to Mobile (390px) preview' : 'Switch to Desktop preview'}
              side="bottom"
            >
              <button
                type="button"
                aria-label="Toggle preview viewport"
                onClick={() => setPreviewViewport((v) => (v === 'desktop' ? 'mobile' : 'desktop'))}
                className={cn(
                  'grid h-6 w-6 cursor-pointer place-items-center rounded-md border transition-colors',
                  previewViewport === 'mobile'
                    ? 'border-[var(--accent)] text-[var(--accent)] bg-[var(--accent)]/10'
                    : 'border-[var(--border)] bg-[var(--surface)] text-[var(--muted)] hover:text-[var(--fg)]',
                )}
              >
                {previewViewport === 'mobile' ? <Smartphone size={11.5} /> : <Monitor size={11.5} />}
              </button>
            </ZenkoTooltip>

            <ZenkoTooltip
              label={stageLayout === 'split' ? 'Stack preview on top' : 'Pin preview side-by-side'}
              side="bottom"
            >
              <button
                type="button"
                aria-label="Toggle split or stacked preview layout"
                onClick={() => setStageLayout((v) => (v === 'split' ? 'stacked' : 'split'))}
                className="hidden h-6 w-6 cursor-pointer place-items-center rounded-md border border-[var(--border)] bg-[var(--surface)] text-[var(--muted)] transition-colors hover:text-[var(--fg)] xl:grid"
              >
                {stageLayout === 'split' ? <PanelTop size={11.5} /> : <Columns2 size={11.5} />}
              </button>
            </ZenkoTooltip>

            <ZenkoTooltip
              label={ui.mode === 'light' ? 'Preview in Dark' : 'Preview in Light'}
              side="bottom"
            >
              <ThemeToggle
                mode={activeMode}
                variant={themeTransition}
                start="top-right"
                onToggle={toggleMode}
                className="h-6 w-6 rounded-md border border-[var(--border)] bg-[var(--surface)] text-[var(--muted)] hover:text-[var(--fg)]"
                iconClassName="size-3"
              />
            </ZenkoTooltip>
          </div>
        </div>

        {/* Preview Body — Single Live Stage OR Compare All Variants Matrix */}
        {compareMode && primaryCompareControl ? (
          <CompactScrollArea autoHeight viewportClassName="max-h-[540px] p-4">
            <div className="mb-2.5 flex items-center justify-between font-mono text-[10.5px] text-[var(--muted)]">
              <span>Comparing: {primaryCompareControl.label}</span>
              <span>Click any card to apply</span>
            </div>
            <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
              {primaryCompareControl.options.slice(0, 8).map((opt) => {
                const isSelected = String(getByPath(ui, primaryCompareControl.path)) === opt.value
                const variantUi = structuredClone(ui)
                setByPath(variantUi, primaryCompareControl.path, opt.value)
                return (
                  <div
                    key={opt.value}
                    role="button"
                    tabIndex={0}
                    onClick={() => {
                      onPatchUi((draft) => setByPath(draft, primaryCompareControl.path, opt.value))
                      setCompareMode(false)
                    }}
                    onKeyDown={(e) => {
                      if (e.key === 'Enter') {
                        onPatchUi((draft) => setByPath(draft, primaryCompareControl.path, opt.value))
                        setCompareMode(false)
                      }
                    }}
                    className={cn(
                      'flex cursor-pointer flex-col gap-2 rounded-xl border p-3 transition-colors',
                      isSelected
                        ? 'border-[var(--accent)] bg-[color-mix(in_srgb,var(--accent)_7%,var(--surface))]'
                        : 'border-[var(--border)] bg-[var(--surface)]/45 hover:border-[var(--fg)]/30',
                    )}
                  >
                    <div className="flex items-center justify-between gap-2">
                      <span className="text-[12px] font-semibold text-[var(--fg)]">{opt.label}</span>
                      {isSelected && (
                        <span className="rounded-full bg-[var(--accent)] px-1.5 py-px font-mono text-[9px] text-[var(--primary-fg)]">
                          Active
                        </span>
                      )}
                    </div>
                    <div className="pointer-events-none flex items-center justify-center overflow-hidden rounded-lg border border-[var(--border)]/60 bg-[var(--bg)] p-2.5">
                      <div className="w-full origin-top scale-[0.88]">
                        {renderStudioPreview(activeSub.preview, {
                          ...previewContext,
                          ui: variantUi,
                        })}
                      </div>
                    </div>
                  </div>
                )
              })}
            </div>
          </CompactScrollArea>
        ) : (
          <div className="flex min-h-[260px] items-center justify-center p-4 sm:p-6">
            <div
              className={cn(
                'flex w-full items-center justify-center transition-all duration-200',
                previewViewport === 'mobile' &&
                  'max-w-[390px] rounded-2xl border border-[var(--border-strong)] bg-[var(--bg)] p-3 shadow-xl',
              )}
            >
              <AnimatePresence mode="wait" initial={false}>
                <motion.div
                  key={previewAnimKey}
                  initial={reduce ? { opacity: 1 } : { opacity: 0, y: 6, scale: 0.99 }}
                  animate={{ opacity: 1, y: 0, scale: 1 }}
                  exit={reduce ? { opacity: 0 } : { opacity: 0, y: -4, scale: 0.99 }}
                  transition={{ duration: reduce ? 0 : 0.18, ease: EASE_OUT }}
                  className="flex w-full items-center justify-center"
                >
                  {renderStudioPreview(activeSub.preview, previewContext)}
                </motion.div>
              </AnimatePresence>
            </div>
          </div>
        )}
      </div>
    )
  }

  /** Renders a category's multi-level hierarchical children inside the Left Menubar. */
  const renderCategoryTree = (cat: StudioCategory) => {
    const entries = buildCategoryHierarchy(cat.sub_components)
    return (
      <div className="flex flex-col gap-0.5 border-l border-[var(--border)] pl-2.5">
        {entries.map((entry) => {
          if (entry.kind === 'leaf') {
            const sub = entry.sub
            const isSubActive =
              selected.kind === 'component' &&
              selected.categoryId === cat.id &&
              selected.subId === sub.id
            const isMod = modifiedMaps.subMod.has(`${cat.id}::${sub.id}`)
            return (
              <button
                key={sub.id}
                type="button"
                onClick={() => selectSubComponent(cat.id, sub)}
                className={cn(
                  'flex w-full cursor-pointer items-center justify-between gap-1.5 rounded-md px-2 py-1 text-left text-[12px] transition-colors',
                  isSubActive
                    ? 'bg-[var(--bg)] font-medium text-[var(--accent)]'
                    : 'text-[var(--muted)] hover:text-[var(--fg)]',
                )}
              >
                <span className="truncate">{sub.label}</span>
                {isMod && <span className="h-1.5 w-1.5 shrink-0 rounded-full bg-[var(--accent)]" />}
              </button>
            )
          }

          const groupKey = `${cat.id}::${entry.name}`
          const isGroupOpen = expandedGroups[groupKey] ?? true
          const groupHasActive =
            selected.kind === 'component' &&
            selected.categoryId === cat.id &&
            entry.items.some((s) => s.id === selected.subId)

          return (
            <div key={groupKey} className="mt-1 flex flex-col">
              <button
                type="button"
                onClick={() =>
                  setExpandedGroups((prev) => ({ ...prev, [groupKey]: !isGroupOpen }))
                }
                className={cn(
                  'flex w-full cursor-pointer items-center justify-between rounded-md px-2 py-1 text-left text-[11.5px] font-medium transition-colors',
                  groupHasActive
                    ? 'text-[var(--fg)]'
                    : 'text-[var(--muted)]/85 hover:text-[var(--fg)]',
                )}
              >
                <span className="truncate">{entry.name}</span>
                <ChevronRight
                  size={11.5}
                  className={cn(
                    'shrink-0 text-[var(--muted)] transition-transform duration-150',
                    isGroupOpen && 'rotate-90',
                  )}
                />
              </button>
              {isGroupOpen && (
                <div className="ml-2 mt-0.5 flex flex-col gap-0.5 border-l border-[var(--border)]/70 pl-2">
                  {entry.items.map((sub) => {
                    const isSubActive =
                      selected.kind === 'component' &&
                      selected.categoryId === cat.id &&
                      selected.subId === sub.id
                    const isMod = modifiedMaps.subMod.has(`${cat.id}::${sub.id}`)
                    return (
                      <button
                        key={sub.id}
                        type="button"
                        onClick={() => selectSubComponent(cat.id, sub)}
                        className={cn(
                          'flex w-full cursor-pointer items-center justify-between gap-1.5 rounded-md px-2 py-1 text-left text-[11.5px] transition-colors',
                          isSubActive
                            ? 'bg-[var(--bg)] font-medium text-[var(--accent)]'
                            : 'text-[var(--muted)] hover:text-[var(--fg)]',
                        )}
                      >
                        <span className="truncate">{sub.label}</span>
                        {isMod && (
                          <span className="h-1.5 w-1.5 shrink-0 rounded-full bg-[var(--accent)]" />
                        )}
                      </button>
                    )
                  })}
                </div>
              )}
            </div>
          )
        })}
      </div>
    )
  }

  const stageBody = (
    <div
      className={cn(
        'mx-auto flex w-full flex-col gap-6',
        selected.kind === 'component' && !isGalleryPage && stageLayout === 'split'
          ? 'max-w-[1380px]'
          : 'max-w-[1120px]',
      )}
    >
      {/* Top Header + Breadcrumb Hierarchy + Live Animation Controls + Reset & Prev/Next */}
      <div className="flex flex-wrap items-start justify-between gap-4">
        <div>
          {selected.kind === 'component' && activeCategory && activeSub && (
            <div className="mb-1 font-mono text-[11px] text-[var(--muted)]">
              Studio / {activeCategory.label}
              {activeSub.group ? ` / ${activeSub.group}` : ''}
            </div>
          )}
          <h1
            className="text-[26px] font-semibold tracking-[-0.03em] text-[var(--fg)] sm:text-[28px]"
            style={{ fontFamily: 'var(--font-display)' }}
          >
            {selected.kind === 'global_theme'
              ? 'Global Theme & Palette'
              : activeSub?.label || activeCategory?.label || 'Component'}
          </h1>
          <p className="mt-1 max-w-2xl text-[13px] leading-relaxed text-[var(--muted)]">
            {selected.kind === 'global_theme'
              ? 'All components across Zenko strictly inherit these global 60/30/10 colors. Fonts are configured globally under Foundation → Global Typography.'
              : activeSub?.description || activeCategory?.description}
          </p>
        </div>

        <div className="flex flex-wrap items-center gap-1.5">
          {selected.kind === 'component' && pageHasAnimation && (
            <>
              <ZenkoTooltip
                label={animPlaying ? 'Pause live preview animations' : 'Play live preview animations'}
                side="bottom"
              >
                <button
                  type="button"
                  onClick={() => setAnimPlaying((p) => !p)}
                  className={cn(
                    'z-btn z-btn-sm',
                    animPlaying
                      ? 'border border-[var(--accent)]/55 bg-[color-mix(in_srgb,var(--accent)_13%,transparent)] text-[var(--accent)]'
                      : 'z-btn-secondary',
                  )}
                >
                  {animPlaying ? <Pause size={11.5} /> : <Play size={11.5} />}
                  <span>{animPlaying ? 'Live' : 'Paused'}</span>
                </button>
              </ZenkoTooltip>
              <ZenkoTooltip label="Replay all live animations from start" side="bottom">
                <button
                  type="button"
                  onClick={() => {
                    setAnimPlaying(true)
                    setAnimReplayTick((t) => t + 1)
                  }}
                  aria-label="Replay animations"
                  className="z-btn z-btn-secondary z-btn-icon h-8 w-8 rounded-lg"
                >
                  <RotateCcw size={12.5} />
                </button>
              </ZenkoTooltip>
            </>
          )}
          {selected.kind === 'component' && isGalleryPage && (
            <ZenkoTooltip
              label={showGalleryStage ? 'Hide composite live stage' : 'Open composite live stage'}
              side="bottom"
            >
              <button
                type="button"
                onClick={() => setShowGalleryStage((v) => !v)}
                className={cn(
                  'z-btn z-btn-sm',
                  showGalleryStage
                    ? 'border border-[var(--accent)]/55 bg-[color-mix(in_srgb,var(--accent)_12%,transparent)] text-[var(--accent)]'
                    : 'z-btn-secondary',
                )}
              >
                <Eye size={12} />
                <span>Stage</span>
              </button>
            </ZenkoTooltip>
          )}
          {selected.kind === 'component' && activeSubHasModifications && (
            <ZenkoTooltip label="Reset only this component page to defaults" side="bottom">
              <button
                type="button"
                onClick={resetActivePage}
                className="z-btn z-btn-secondary z-btn-sm"
              >
                <RotateCcw size={12} /> Reset Page
              </button>
            </ZenkoTooltip>
          )}
          {selected.kind === 'global_theme' && (
            <ZenkoTooltip label="Reset global theme to Zenko Vermilion" side="bottom">
              <button
                type="button"
                onClick={() => onSelectPreset('zenko_vermilion', 'dark')}
                className="z-btn z-btn-secondary z-btn-sm"
              >
                <RotateCcw size={12} /> Reset Theme
              </button>
            </ZenkoTooltip>
          )}
          <ZenkoTooltip label="Previous page" side="bottom">
            <button
              type="button"
              onClick={() => goStep(-1)}
              aria-label="Previous component"
              className="z-btn z-btn-secondary z-btn-icon h-8 w-8 rounded-lg"
            >
              <ArrowLeft size={13.5} />
            </button>
          </ZenkoTooltip>
          <ZenkoTooltip label="Next page" side="bottom">
            <button
              type="button"
              onClick={() => goStep(1)}
              aria-label="Next component"
              className="z-btn z-btn-secondary z-btn-icon h-8 w-8 rounded-lg"
            >
              <ArrowRight size={13.5} />
            </button>
          </ZenkoTooltip>
        </div>
      </div>

      {/* GLOBAL THEME PAGE — Curated 60/30/10 Presets + Custom Palette Studio (Fonts live in Foundation -> Global Typography) */}
      {selected.kind === 'global_theme' && (
        <div className="flex flex-col gap-6">
          <div className="flex flex-wrap items-center justify-between gap-3 border-b border-[var(--border)] pb-3">
            <div className="flex items-center gap-2.5">
              <ThemeToggle
                mode={activeMode}
                variant={themeTransition}
                start="top-left"
                onToggle={toggleMode}
                className="h-8 w-8 rounded-lg border border-[var(--border)] bg-[var(--surface)] text-[var(--fg)] hover:border-[var(--accent)]/50"
                iconClassName="size-4"
              />
              <span className="text-[12.5px] font-medium text-[var(--fg)]">
                {activeMode === 'dark' ? 'Dark Mode' : 'Light Mode'}
              </span>
              <span className="rounded-md border border-[var(--border)] bg-[var(--surface)] px-2 py-0.5 font-mono text-[10.5px] text-[var(--muted)]">
                60 / 30 / 10 global tokens
              </span>
            </div>

            <div className="flex items-center gap-2">
              <button
                type="button"
                onClick={() => {
                  const cat = studioSchema.find((c) => c.id === 'chat_page')
                  const sub = cat?.sub_components.find((s) => s.id === 'chat_style_presets')
                  if (cat && sub) selectSubComponent(cat.id, sub)
                }}
                className="z-btn z-btn-secondary z-btn-sm"
              >
                <Sparkles size={12} /> Prebuilt Chat UI Styles
              </button>
            </div>
          </div>

          <ThemeSelector
            themes={presets}
            value={ui.preset_id}
            mode={activeMode}
            onChange={onSelectPreset}
          />

          {/* Custom Colors Section */}
          <div className="z-surface-card flex flex-col gap-5 p-5">
            <div className="flex flex-wrap items-start justify-between gap-3">
              <div>
                <div className="flex items-center gap-2 text-[15px] font-semibold text-[var(--fg)]">
                  <Sliders size={15} style={{ color: 'var(--accent)' }} />
                  <span>Custom 60/30/10 Palette</span>
                </div>
                <p className="mt-0.5 text-[12px] text-[var(--muted)]">
                  Swap your single 10% accent or fine-tune canvas &amp; surface tokens — every component inherits these automatically.
                </p>
              </div>
              <button
                type="button"
                onClick={() => onSelectPreset(ui.preset_id || 'zenko_vermilion', activeMode)}
                className="z-btn z-btn-secondary z-btn-sm"
              >
                <RotateCcw size={12} /> Restore Preset Colors
              </button>
            </div>

            <ColorSelector
              value={ui.colors.accent.toLowerCase()}
              onValueChange={(hex) =>
                onPatchUi((draft) => {
                  draft.colors.accent = hex
                  draft.colors.primary = hex
                })
              }
            >
              <ColorSelectorLabel className="mb-2 text-[12px] text-[var(--muted)]">
                Quick Accent Swatches
              </ColorSelectorLabel>
              <ColorSelectorList className="gap-2.5">
                {CURATED_ACCENT_SWATCHES.map((swatch) => (
                  <ColorSelectorItem
                    key={swatch.id}
                    value={swatch.id}
                    color={swatch.color}
                    label={swatch.label}
                    className="size-9 border-[var(--border)] bg-[var(--card)]"
                  />
                ))}
              </ColorSelectorList>
            </ColorSelector>

            <div className="grid grid-cols-1 gap-3 border-t border-[var(--border)]/70 pt-4 sm:grid-cols-2 lg:grid-cols-4">
              {CUSTOM_COLOR_SLOTS.map((slot) => (
                <div
                  key={slot.key}
                  className="z-card-item relative flex flex-col gap-2 p-3 focus-within:z-30"
                >
                  <div>
                    <div className="text-[12px] font-medium text-[var(--fg)]">{slot.label}</div>
                    <div className="text-[10.5px] text-[var(--muted)]">{slot.hint}</div>
                  </div>
                  <ColorPicker
                    value={ui.colors[slot.key]}
                    alpha={false}
                    onValueChange={(hex) => applyColorToken(slot, hex)}
                    aria-label={slot.label}
                  >
                    <ColorPickerTrigger className="h-9 w-full justify-start border-[var(--border)] bg-[var(--bg)] text-[12px]" />
                    <ColorPickerContent side="right-up">
                      <ColorPickerArea />
                      <ColorPickerHue />
                      <div className="flex items-center gap-2">
                        <ColorPickerHexInput />
                        <ColorPickerEyeDropper />
                      </div>
                      <ColorPickerChannels format="rgb" />
                      <ColorPickerPresets>
                        {slot.presets.map((p) => (
                          <ColorPickerPreset key={p} value={p} />
                        ))}
                      </ColorPickerPresets>
                    </ColorPickerContent>
                  </ColorPicker>
                </div>
              ))}
            </div>
          </div>
        </div>
      )}

      {/* COMPONENT PAGE — Minimal Gallery-First (openz style) OR Full Interactive Composite Stage */}
      {selected.kind === 'component' && activeCategory && activeSub && (
        isGalleryPage ? (
          <div className="flex min-w-0 flex-col gap-5">
            {/* Optional Composite Stage (toggled via Stage button in header) */}
            {showGalleryStage && renderPreviewCard()}

            {/* Compact Minimal Toolbar Strip for Secondary Structural Controls (Borders, Bgs, Toggles, Sliders) */}
            {gallerySplit.toolbarControls.length > 0 && (
              <div className="flex flex-wrap items-center gap-2.5 rounded-2xl border border-[var(--border)]/80 bg-[var(--surface)]/55 p-3">
                {gallerySplit.toolbarControls.map((ctrl) => renderCompactToolbarControl(ctrl))}
              </div>
            )}

            {/* Spacious Live Real-Component Variant Galleries */}
            <div className="flex flex-col gap-7">
              {gallerySplit.galleryControls.map((ctrl) => renderVariantGalleryControl(ctrl))}
            </div>
          </div>
        ) : (
          <div
            className={cn(
              'grid gap-6',
              stageLayout === 'split'
                ? 'grid-cols-1 xl:grid-cols-[minmax(0,1fr)_480px] xl:items-start'
                : 'grid-cols-1',
            )}
          >
            {/* In stacked mode preview sits on top; in split mode preview stays sticky on the right */}
            {stageLayout === 'stacked' && renderPreviewCard()}

            <div className="flex min-w-0 flex-col gap-6">
              {/* Prebuilt Chat UI Styles Live Animated Variant Gallery on chat_style_presets */}
              {activeSub.id === 'chat_style_presets' && chatUiPresets.length > 0 && (
                <div className="flex flex-col gap-3">
                  <div className="flex items-center justify-between gap-2">
                    <div>
                      <div className="text-[13.5px] font-semibold text-[var(--fg)]">
                        Prebuilt Chat UI Archetypes
                      </div>
                      <div className="text-[11.5px] text-[var(--muted)]">
                        Watch each agent workflow animate live, hover to preview full chat, click to apply without touching your global colors or fonts.
                      </div>
                    </div>
                    <span className="inline-flex shrink-0 items-center gap-1 font-mono text-[10px] text-[var(--muted)]">
                      <Eye size={11} /> Live preview
                    </span>
                  </div>

                  <div
                    className="grid grid-cols-1 gap-3.5 sm:grid-cols-2"
                    onMouseLeave={() => setHoverPreview(null)}
                  >
                    {chatUiPresets.map((preset) => {
                      const isActive = ui.components.chat_page.chat_style_preset === preset.id
                      return (
                        <VariantPreviewCard
                          key={preset.id}
                          title={preset.label}
                          description={preset.tagline}
                          selected={isActive}
                          isDefault={preset.id === 'minimal_chain'}
                          animated={true}
                          tall={true}
                          onHoverStart={() => setHoverPreview({ kind: 'chat_preset', preset })}
                          onHoverEnd={() => setHoverPreview(null)}
                          onSelect={() => {
                            setHoverPreview(null)
                            onApplyChatPreset?.(preset)
                          }}
                        >
                          <LiveVariantPreview
                            path="components.chat_page.execution_flow_mode"
                            value={preset.execution_flow_mode}
                            ui={ui}
                            activeModel={activeModel}
                            activeMode={activeMode}
                            playing={animPlaying}
                            replayTick={animReplayTick}
                          />
                        </VariantPreviewCard>
                      )
                    })}
                  </div>
                </div>
              )}

              {/* Schema Controls */}
              {activeSub.controls.map((ctrl) => renderControl(ctrl))}

              {/* Custom Font Upload Studio lives exclusively in Foundation -> Global Typography (UI Typeface) */}
              {activeSub.id === 'ui_typeface' && (
                <CustomFontStudio
                  typography={ui.typography}
                  onPatchTypography={(mutator) =>
                    onPatchUi((draft) => {
                      mutator(draft.typography)
                    })
                  }
                />
              )}
            </div>

            {stageLayout === 'split' && (
              <div className="order-first xl:order-last xl:sticky xl:top-6">{renderPreviewCard()}</div>
            )}
          </div>
        )
      )}
    </div>
  )

  return (
    <div className="relative flex h-full w-full min-w-0 flex-1 overflow-hidden bg-[var(--bg)]">
      {/* Mobile Sidebar Backdrop */}
      {mobileNavOpen && (
        <button
          type="button"
          aria-label="Close component menu"
          onClick={() => setMobileNavOpen(false)}
          className="fixed inset-0 z-30 bg-black/55 backdrop-blur-[2px] md:hidden"
        />
      )}

      {/* Left Hierarchical Component Tree Sidebar */}
      <aside
        className={cn(
          'fixed inset-y-0 left-0 z-40 flex w-[274px] max-w-[85vw] shrink-0 flex-col border-r border-[var(--border)] bg-[var(--bg)] transition-transform duration-200 md:static md:translate-x-0',
          mobileNavOpen ? 'translate-x-0 shadow-2xl' : '-translate-x-full',
        )}
      >
        <div className="flex items-center justify-between border-b border-[var(--border)] px-4 py-3.5">
          <button
            type="button"
            onClick={onBackToChat}
            className="inline-flex cursor-pointer items-center gap-1.5 text-[12.5px] font-medium text-[var(--muted)] transition-colors hover:text-[var(--fg)]"
          >
            <ArrowLeft size={14} />
            <span>Back to Chat</span>
          </button>
          <ZenkoTooltip
            label={ui.mode === 'light' ? 'Switch to Dark mode' : 'Switch to Light mode'}
            side="bottom"
          >
            <ThemeToggle
              mode={activeMode}
              variant={themeTransition}
              start="top-left"
              onToggle={toggleMode}
              aria-label="Switch global Dark / Light theme"
              className="h-7 w-7 rounded-lg border border-[var(--border)] bg-[var(--surface)] text-[var(--muted)] hover:text-[var(--fg)]"
              iconClassName="size-3.5"
            />
          </ZenkoTooltip>
        </div>

        <div className="border-b border-[var(--border)]/70 px-3 py-2.5">
          <div className="relative flex items-center">
            <Search
              size={13}
              className="pointer-events-none absolute left-2.5 z-10 text-[var(--muted)]"
            />
            <SmoothCaretInput
              ref={searchInputRef}
              value={searchQuery}
              onChange={(e) => setSearchQuery(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === 'Enter' && searchResults.length > 0) {
                  const first = searchResults[0]
                  const targetNode = first.node
                  if (targetNode.kind === 'global_theme') {
                    setSelected({ kind: 'global_theme' })
                  } else {
                    const cat = studioSchema.find((c) => c.id === targetNode.categoryId)
                    const sub = cat?.sub_components.find((s) => s.id === targetNode.subId)
                    if (cat && sub) selectSubComponent(cat.id, sub)
                  }
                  if (first.controlPath) setHighlightedPath(first.controlPath)
                }
              }}
              placeholder="Search settings... (/)"
              aria-label="Search Theme Studio settings"
              className="w-full rounded-lg border border-[var(--border)] bg-[var(--surface)]/80 py-1.5 pl-8 pr-7 text-[12px] text-[var(--fg)] placeholder:text-[var(--muted)]/70 transition-colors focus:border-[var(--accent)] focus:outline-none"
            />
            {searchQuery && (
              <button
                type="button"
                aria-label="Clear search"
                onClick={() => setSearchQuery('')}
                className="absolute right-2 flex h-4 w-4 cursor-pointer items-center justify-center rounded text-[var(--muted)] hover:text-[var(--fg)]"
              >
                <X size={11.5} />
              </button>
            )}
          </div>
        </div>

        <CompactScrollArea className="flex-1" viewportClassName="px-3 py-4 pr-3.5">
          <nav>
            {searchQuery.trim() ? (
              <div className="flex flex-col gap-1.5">
                <div className="mb-1 flex items-center justify-between px-2 font-mono text-[10.5px] text-[var(--muted)]">
                  <span>Results ({searchResults.length})</span>
                  <button
                    type="button"
                    onClick={() => setSearchQuery('')}
                    className="cursor-pointer text-[var(--accent)] hover:underline"
                  >
                    Reset
                  </button>
                </div>
                {searchResults.length === 0 ? (
                  <div className="rounded-lg border border-dashed border-[var(--border)] px-3 py-4 text-center text-[11.5px] text-[var(--muted)]">
                    No customization controls match &ldquo;{searchQuery.trim()}&rdquo;.
                  </div>
                ) : (
                  searchResults.map((hit) => (
                    <button
                      key={hit.key}
                      type="button"
                      onClick={() => {
                        const targetNode = hit.node
                        if (targetNode.kind === 'global_theme') {
                          setSelected({ kind: 'global_theme' })
                        } else {
                          const cat = studioSchema.find((c) => c.id === targetNode.categoryId)
                          const sub = cat?.sub_components.find((s) => s.id === targetNode.subId)
                          if (cat && sub) selectSubComponent(cat.id, sub)
                        }
                        if (hit.controlPath) setHighlightedPath(hit.controlPath)
                      }}
                      className="flex w-full cursor-pointer flex-col gap-0.5 rounded-lg border border-transparent px-2.5 py-2 text-left transition-colors hover:border-[var(--border)] hover:bg-[var(--surface)]"
                    >
                      <span className="text-[12.5px] font-medium text-[var(--fg)]">{hit.title}</span>
                      <span className="font-mono text-[10px] text-[var(--muted)]">{hit.breadcrumb}</span>
                      <span className="truncate text-[11px] text-[var(--accent)]/90">
                        {hit.matchedHint}
                      </span>
                    </button>
                  ))
                )}
              </div>
            ) : (
              <>
                {/* Section 1: Global Theme */}
                <div className="mb-5">
                  <div className="mb-1.5 px-2.5 text-[11px] font-medium text-[var(--muted)]">
                    Global Theme
                  </div>
                  <button
                    type="button"
                    onClick={() => {
                      setSelected({ kind: 'global_theme' })
                      setMobileNavOpen(false)
                    }}
                    className={cn(
                      'flex w-full cursor-pointer items-center justify-between rounded-lg px-2.5 py-2 text-left text-[13px] transition-colors',
                      selected.kind === 'global_theme'
                        ? 'bg-[var(--card)] font-medium text-[var(--fg)]'
                        : 'text-[var(--muted)] hover:bg-[var(--surface)] hover:text-[var(--fg)]',
                    )}
                  >
                    <span className="inline-flex items-center gap-2">
                      <Palette size={13.5} style={{ color: 'var(--accent)' }} />
                      Color Themes
                    </span>
                    <span className="font-mono text-[10px] uppercase text-[var(--muted)]">
                      {ui.mode}
                    </span>
                  </button>
                </div>

                {/* Section 2: 6-Domain Hierarchical Components Tree */}
                <div>
                  <div className="mb-1.5 px-2.5 text-[11px] font-medium text-[var(--muted)]">
                    Components
                  </div>
                  {ui.surface.accordion_style !== 'compact' ? (
                    <BouncyAccordion
                      collapsible
                      radius={0}
                      value={openAccordionId}
                      onValueChange={(nextId) => {
                        setOpenAccordionId(nextId)
                        if (nextId) {
                          const cat = studioSchema.find((c) => c.id === nextId)
                          const alreadyInCat =
                            selected.kind === 'component' && selected.categoryId === nextId
                          if (cat && !alreadyInCat && cat.sub_components[0]) {
                            selectSubComponent(cat.id, cat.sub_components[0])
                          }
                        }
                      }}
                      items={studioSchema.map((cat) => {
                        const isCatActive =
                          selected.kind === 'component' && selected.categoryId === cat.id
                        const hasMod = modifiedMaps.catMod.has(cat.id)
                        return {
                          id: cat.id,
                          title: (
                            <span
                              className={cn(
                                'inline-flex items-center gap-1.5 text-[13px]',
                                isCatActive
                                  ? 'font-semibold text-[var(--fg)]'
                                  : 'font-medium text-[var(--fg)]/85',
                              )}
                            >
                              <span>{cat.label}</span>
                              {hasMod && (
                                <span className="h-1.5 w-1.5 rounded-full bg-[var(--accent)]" />
                              )}
                            </span>
                          ),
                          description: renderCategoryTree(cat),
                        }
                      })}
                      classNames={{
                        root: 'gap-0',
                        item: 'rounded-none border-0 border-b border-[var(--border)]/55 bg-transparent shadow-none last:border-b-0',
                        trigger: 'min-h-[38px] gap-2 px-1.5',
                        chevron: 'h-4 w-4',
                        content: 'px-0',
                        contentInner: 'px-1.5 pb-2.5 pt-0.5',
                        description: 'text-[12px]',
                      }}
                    />
                  ) : (
                    <div className="flex flex-col">
                      {studioSchema.map((cat) => {
                        const isCatActive =
                          selected.kind === 'component' && selected.categoryId === cat.id
                        const isExpanded = Boolean(expandedCategories[cat.id])
                        const hasMod = modifiedMaps.catMod.has(cat.id)
                        return (
                          <div
                            key={cat.id}
                            className="flex flex-col border-b border-[var(--border)]/55 py-1 last:border-b-0"
                          >
                            <button
                              type="button"
                              onClick={() => {
                                const nextExpanded = !isExpanded
                                setExpandedCategories((prev) => ({ ...prev, [cat.id]: nextExpanded }))
                                if (nextExpanded && !isCatActive && cat.sub_components[0]) {
                                  selectSubComponent(cat.id, cat.sub_components[0])
                                }
                              }}
                              className={cn(
                                'flex w-full cursor-pointer items-center justify-between rounded-lg px-2.5 py-1.5 text-left text-[13px] transition-colors',
                                isCatActive
                                  ? 'bg-[var(--card)] font-medium text-[var(--fg)]'
                                  : 'text-[var(--fg)]/80 hover:bg-[var(--surface)] hover:text-[var(--fg)]',
                              )}
                            >
                              <span className="inline-flex min-w-0 items-center gap-1.5">
                                <span className="truncate">{cat.label}</span>
                                {hasMod && (
                                  <span className="h-1.5 w-1.5 shrink-0 rounded-full bg-[var(--accent)]" />
                                )}
                              </span>
                              <ChevronDown
                                size={12.5}
                                className={cn(
                                  'shrink-0 text-[var(--muted)] transition-transform duration-150',
                                  isExpanded && 'rotate-180',
                                )}
                              />
                            </button>

                            {isExpanded && <div className="ml-2 mt-1">{renderCategoryTree(cat)}</div>}
                          </div>
                        )
                      })}
                    </div>
                  )}
                </div>
              </>
            )}
          </nav>
        </CompactScrollArea>

        {/* Saved Profiles & JSON Import/Export Footer */}
        <div className="border-t border-[var(--border)] px-3 py-2.5">
          <button
            type="button"
            onClick={() => setProfilesOpen((v) => !v)}
            className="flex w-full cursor-pointer items-center justify-between rounded-lg px-2 py-1.5 text-[12px] font-medium text-[var(--muted)] transition-colors hover:bg-[var(--surface)] hover:text-[var(--fg)]"
          >
            <span className="inline-flex items-center gap-2">
              <Bookmark size={13} style={{ color: 'var(--accent)' }} />
              <span>Saved Profiles ({profiles.length})</span>
            </span>
            <ChevronDown
              size={12}
              className={cn('transition-transform duration-150', profilesOpen && 'rotate-180')}
            />
          </button>

          {profilesOpen && (
            <div className="mt-2 flex flex-col gap-2 rounded-xl border border-[var(--border)] bg-[var(--surface)] p-2.5">
              <div className="flex max-h-28 flex-col gap-1 overflow-y-auto">
                {profiles.map((p) => (
                  <button
                    key={p.id}
                    type="button"
                    onClick={() => void handleActivateProfile(p)}
                    className={cn(
                      'flex w-full cursor-pointer items-center justify-between rounded-md px-2 py-1 text-left text-[11.5px] transition-colors',
                      p.is_active
                        ? 'bg-[var(--card)] font-medium text-[var(--accent)]'
                        : 'text-[var(--fg)]/80 hover:bg-[var(--card)]',
                    )}
                  >
                    <span className="truncate">{p.name}</span>
                    {p.is_active && <Check size={11} />}
                  </button>
                ))}
              </div>

              <form
                onSubmit={(e) => {
                  e.preventDefault()
                  void handleSaveProfile()
                }}
                className="flex items-center gap-1"
              >
                <input
                  value={newProfileName}
                  onChange={(e) => setNewProfileName(e.target.value)}
                  placeholder="Save current as..."
                  className="h-7 min-w-0 flex-1 rounded-md border border-[var(--border)] bg-[var(--bg)] px-2 text-[11px] text-[var(--fg)] outline-none focus:border-[var(--accent)]"
                />
                <button
                  type="submit"
                  disabled={!newProfileName.trim() || savingProfile}
                  aria-label="Save profile"
                  className="grid h-7 w-7 shrink-0 cursor-pointer place-items-center rounded-md bg-[var(--accent)] text-[var(--primary-fg)] disabled:opacity-40"
                >
                  <Plus size={12.5} />
                </button>
              </form>

              <div className="grid grid-cols-2 gap-1.5 border-t border-[var(--border)]/70 pt-2">
                <button
                  type="button"
                  onClick={handleExportJson}
                  className="inline-flex cursor-pointer items-center justify-center gap-1 rounded-md border border-[var(--border)] bg-[var(--card)] px-2 py-1 text-[10.5px] text-[var(--fg)] hover:border-[var(--fg)]/25"
                >
                  <Download size={11} /> Export JSON
                </button>
                <button
                  type="button"
                  onClick={() => importFileRef.current?.click()}
                  className="inline-flex cursor-pointer items-center justify-center gap-1 rounded-md border border-[var(--border)] bg-[var(--card)] px-2 py-1 text-[10.5px] text-[var(--fg)] hover:border-[var(--fg)]/25"
                >
                  <Upload size={11} /> Import JSON
                </button>
                <input
                  ref={importFileRef}
                  type="file"
                  accept="application/json,.json"
                  className="hidden"
                  onChange={(e) => {
                    const f = e.target.files?.[0]
                    if (f) void handleImportJson(f)
                    e.target.value = ''
                  }}
                />
              </div>
            </div>
          )}
        </div>
      </aside>

      {/* Right Full Studio Stage */}
      <div className="flex min-h-0 min-w-0 flex-1 flex-col">
        {/* Compact Mobile Top Bar (<md) */}
        <div className="flex items-center justify-between gap-2 border-b border-[var(--border)] bg-[var(--bg)] px-4 py-2.5 md:hidden">
          <div className="flex min-w-0 items-center gap-2">
            <button
              type="button"
              onClick={() => setMobileNavOpen(true)}
              aria-label="Open Studio sections"
              className="z-btn z-btn-secondary z-btn-icon h-8 w-8 rounded-lg"
            >
              <PanelLeftOpen size={15} />
            </button>
            <span className="truncate text-[13px] font-medium text-[var(--fg)]">
              {selected.kind === 'global_theme' ? 'Color Themes' : activeSub?.label || 'Appearance Studio'}
            </span>
          </div>
          <button
            type="button"
            onClick={onBackToChat}
            className="inline-flex shrink-0 cursor-pointer items-center gap-1 text-[12px] font-medium text-[var(--muted)] hover:text-[var(--fg)]"
          >
            <ArrowLeft size={13.5} /> Chat
          </button>
        </div>

        <CompactScrollArea
          smooth={ui.motion.smooth_scroll !== false}
          className="min-h-0 min-w-0 flex-1"
          viewportClassName="px-4 py-6 sm:px-8 sm:py-8 lg:px-10"
        >
          {stageBody}
        </CompactScrollArea>
      </div>
    </div>
  )
}
