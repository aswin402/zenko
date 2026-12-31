import { useEffect, useMemo, useRef, useState } from 'react'
import { AnimatePresence, motion, useReducedMotion } from 'motion/react'
import {
  ArrowLeft,
  ArrowRight,
  Bookmark,
  Check,
  ChevronDown,
  ChevronRight,
  Download,
  ImageIcon,
  Moon,
  Palette,
  PanelLeftOpen,
  Plus,
  RotateCcw,
  Search,
  Shapes,
  Sliders,
  Sparkles,
  Sun,
  Type as TypeIcon,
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
import {
  applyZenkoFlavor,
  ZENKO_INBUILT_FLAVORS,
} from '@/lib/zenko-styles'
import {
  deriveAgentFlowPillar,
  derivePillarFromFlowMode,
  getComponentChrome,
  hasCustomChrome,
  PILLAR_DEFAULT_MODE,
  PILLAR_FLOW_MODES,
  resolveComponentChrome,
  syncComponentChromeStyleTag,
} from '@/lib/chrome'
import { EASE_OUT } from '@/lib/ease'
import type {
  ActiveView,
  AgentFlowPillar,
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
import {
  AGENT_PHASE_VOCABULARY_PACKS,
  EDITABLE_AGENT_PHASES,
  resolvePhaseWord,
} from '@/components/chat/ThinkingActivityKit'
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
import { ElasticSlider } from '@/components/sliders/ElasticSlider'
import { ScrubField } from '@/components/sliders/ScrubField'
import { ThemeToggle } from '@/components/motion/theme-toggle'
import { ComponentChromePanel } from '@/components/views/ComponentChromePanel'
import { LoaderDotColorPicker } from '@/components/views/LoaderDotColorPicker'
import { RimLoaderColorPicker } from '@/components/views/RimLoaderColorPicker'
import { TreeRailColorPicker } from '@/components/views/TreeRailColorPicker'
import { CompactScrollArea } from '@/components/ui/CompactScrollArea'
import { CustomFontStudio } from '@/components/ui/CustomFontStudio'
import { ThemeSelector } from '@/components/ui/ThemeSelector'
import { ZenkoTooltip } from '@/components/ui/Tooltip'
import { ZenkoSelect } from '@/components/ui/ZenkoSelect'
import {
  HOVER_INTERACTIVE_PREVIEW_KEYS,
  REPLAYABLE_PREVIEW_KEYS,
} from '@/components/views/StudioAnimatedPreviews'
import { renderStudioPreview } from '@/components/views/StudioPreviews'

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
    hint: 'Primary actions, active indicators & focus',
    syncPrimaryAccent: true,
    presets: ['#ea5829', '#ff5a26', '#f59e0b', '#10b981', '#06b6d4', '#818cf8', '#e11d48'],
  },
  {
    key: 'background',
    label: 'Canvas Background (60%)',
    hint: 'Main matte workspace canvas',
    presets: ['#0a0a0b', '#000000', '#0e0c0a', '#0a0c14', '#fafafa', '#f7f5f0'],
  },
  {
    key: 'surface',
    label: 'Secondary Surface (30%)',
    hint: 'Sidebars, showcases & popovers',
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
  buttons: { style: 'ghost', shape: 'soft', size: 'default', motion: 'scale_press' },
  icons: { pack: 'itshover', stroke_width: 1.75, style: 'outline', size_px: 16, overrides: {} },
  surface: {
    card_style: 'ghost_hairline',
    card_border_style: 'inherit',
    card_bg_style: 'inherit',
    bg_pattern: 'clean',
    radius_px: 9,
    border_contrast: 'normal',
    scrollbar_style: 'minimal',
    scrollbar_width_px: 2,
    scrollbar_thumb_height_px: 20,
    scrollbar_horizontal_thumb_width_px: 36,
    scrollbar_color: 'theme_accent',
    scrollbar_custom_color: '',
    scroll_indicator: 'skiper87_fade',
    input_caret_style: 'glow_beam',
    tabs_variant: 'underline',
    accordion_style: 'bouncy',
    alert_style: 'beui_alert',
    command_palette_style: 'default',
    toast_style: 'beui_toast_stack',
    toast_position: 'bottom_right',
    link_hover_style: 'zenko_underline',
    modal_style: 'scale',
    popover_style: 'gooey',
    menu_open_animation: 'blur_rise',
    element_chrome: 'borderless',
    table_style: 'striped',
    tooltip_style: 'minimal_glass',
    tooltip_shape: 'pill',
    tooltip_motion: 'spring',
    show_hover_hints: true,
    badge_style: 'beui_animated_badge',
    checkbox_style: 'beui_checkbox',
  },
  typography: { ui_font: 'obel_mono', mono_font: 'jetbrains', base_size_px: 14 },
  layout: {
    density: 'balanced',
    sidebar_mode: 'fixed',
    chat_layout: 'editorial',
    show_inspector: false,
  },
  motion: {
    preset: 'snappy',
    orb_style: 'hidden',
    theme_transition: 'circle-blur',
    theme_toggle_icon: 'default',
    smooth_scroll: true,
  },
  widgets: {
    show_thinking: true,
    show_cost_badges: true,
    show_timestamps: true,
    show_line_numbers: true,
    show_shortcut_hints: true,
  },
  components: DEFAULT_COMPONENT_SLOTS,
}

/**
 * All ChatCN Chat Page components remain individually browsable in the Studio sidebar
 * across their organized groups so users can inspect and customize every component freely.
 */
const SUB_VISIBILITY_RULES: Readonly<Record<string, (ui: UiCustomization) => boolean>> = {}

function isSubVisibleForUi(sub: StudioSubComponent, ui: UiCustomization): boolean {
  const pred = SUB_VISIBILITY_RULES[sub.id]
  return pred ? pred(ui) : true
}

/**
 * Context-aware progressive visibility rules for dependent controls.
 */
const CONTROL_VISIBILITY_RULES: Readonly<Record<string, (ui: UiCustomization) => boolean>> = {
  'components.chat_page.chatcn_context_meter_variant': (ui) =>
    ui.components.chat_page.chatcn_show_context_meter !== false,
  'components.chat_page.background_image_url': (ui) =>
    (ui.components.chat_page.background_skin || 'none') === 'custom_image',
  'components.chat_page.background_blur_px': (ui) =>
    (ui.components.chat_page.background_skin || 'none') === 'custom_image',
  'components.chat_page.background_opacity': (ui) =>
    (ui.components.chat_page.background_skin || 'none') !== 'none',
  'components.chat_page.background_scrim': (ui) =>
    (ui.components.chat_page.background_skin || 'none') !== 'none',
  'components.chat_page.background_motion_speed': (ui) => {
    const skin = ui.components.chat_page.background_skin || 'none'
    return skin !== 'none' && skin !== 'custom_image'
  },
  'components.browser.beam_strength': (ui) =>
    (ui.components.browser?.beam_style || 'md') !== 'none',
  'components.browser.cursor_size_px': (ui) =>
    ui.components.browser?.cursor_enabled !== false,
}

function isControlVisibleForUi(ctrl: StudioControl, ui: UiCustomization): boolean {
  const pred = CONTROL_VISIBILITY_RULES[ctrl.path]
  return pred ? pred(ui) : true
}

function getDefaultControlValue(path: string): any {
  const fromBaseline = getByPath(DEFAULT_UI_BASELINE, path)
  if (fromBaseline !== undefined) return fromBaseline
  if (path.startsWith('components.chat_page.component_chrome.')) return 'inherit'
  if (path.startsWith('components.chat_page.artifact_styles.')) return 'rich'
  return undefined
}

function getEffectiveControlValue(ui: UiCustomization, path: string): any {
  if (path === 'components.chat_page.agent_flow_pillar') {
    return deriveAgentFlowPillar(ui.components.chat_page)
  }
  const cur = getByPath(ui, path)
  if (cur !== undefined && cur !== '') return cur
  return getDefaultControlValue(path)
}

function filterControlOptionsForUi(ctrl: StudioControl, ui: UiCustomization) {
  if (ctrl.path === 'components.chat_page.execution_flow_mode') {
    const pillar = deriveAgentFlowPillar(ui.components.chat_page)
    const allowed = PILLAR_FLOW_MODES[pillar]
    const filtered = ctrl.options.filter((o) => allowed.includes(o.value))
    return filtered.length > 0 ? filtered : ctrl.options
  }
  return ctrl.options
}

type GlobalThemeSection = 'styles' | 'themes' | 'fonts' | 'icons'

interface GlobalThemeSectionMeta {
  id: GlobalThemeSection
  label: string
  heading: string
  description: string
  keywords: string[]
}

const GLOBAL_THEME_SECTIONS: readonly GlobalThemeSectionMeta[] = [
  {
    id: 'styles',
    label: 'Inbuilt Zenko Flavors',
    heading: 'Inbuilt Zenko Flavors',
    description:
      'Curated component & layout flavors — switch your entire workspace craft in one click while keeping your active theme colors intact.',
    keywords: ['inbuilt', 'zenko flavors', 'flavors', 'bundles', 'signature', 'breeze', 'v0', 'editorial', 'terminal', 'atelier', 'kinetic', 'circuit', 'kaomoji', 'zen'],
  },
  {
    id: 'themes',
    label: 'Themes & Colors',
    heading: 'Themes & Colors',
    description:
      'Global 60/30/10 color palette, Dark/Light mode, and custom accent/surface tokens inherited cleanly by every component.',
    keywords: ['theme', 'color', 'palette', 'dark mode', 'light mode', 'accent', 'oled', 'vermilion', 'preset'],
  },
  {
    id: 'fonts',
    label: 'Fonts',
    heading: 'Global Fonts & Typography',
    description:
      'Interface typeface, code/monospace font, custom uploaded fonts, and base size scale shared across Zenko.',
    keywords: ['font', 'typography', 'typeface', 'mono', 'code font', 'custom font', 'scale', 'size'],
  },
  {
    id: 'icons',
    label: 'Icons',
    heading: 'Global Icons',
    description:
      'Icon pack family, stroke weight, outline/solid/duotone style, and slot overrides shared globally.',
    keywords: ['icon', 'icons', 'pack', 'stroke', 'lucide', 'itshover', 'phosphor', 'glyph'],
  },
]

type NavNode =
  | { kind: 'global_theme'; section: GlobalThemeSection }
  | { kind: 'component'; categoryId: string; subId: string }

type GroupedSubEntry =
  | { kind: 'leaf'; sub: StudioSubComponent }
  | { kind: 'group'; name: string; items: StudioSubComponent[] }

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
  for (const cat of schema) {
    if (cat.sub_components.some((s) => s.id === target.subId)) {
      return { kind: 'component', categoryId: cat.id, subId: target.subId }
    }
  }
  if (exactCat && exactCat.sub_components[0]) {
    return { kind: 'component', categoryId: exactCat.id, subId: exactCat.sub_components[0].id }
  }
  return { kind: 'global_theme', section: 'styles' }
}

function isControlModified(ui: UiCustomization, ctrl: StudioControl): boolean {
  if (ctrl.kind === 'icon_overrides') {
    return Object.keys(ui.icons.overrides || {}).length > 0
  }
  if (ctrl.kind === 'surface_chrome') {
    const key = ctrl.path.split('.').pop() || ''
    return hasCustomChrome(getComponentChrome(ui.components.chat_page, key))
  }
  const cur = getEffectiveControlValue(ui, ctrl.path)
  const base = getDefaultControlValue(ctrl.path)
  if (base === undefined || cur === undefined) return false
  return String(cur) !== String(base)
}

/**
 * Serene, single-stage Appearance & Component Studio.
 *
 * Design architecture:
 * - One calm full-component showcase stage at top (zero noisy multi-card loops or mini-wireframes)
 * - Play-once + quiet Replay for animated flows; hover/click-only motion for interactive elements
 * - Clean minimal Style selector directly below the showcase
 * - Context-aware flat Customize property rows (borders, backgrounds, radius, toggles, sliders)
 * - Strict 60/30/10 global theme & typography discipline (zero per-component color/font overrides)
 */
export function AppearanceStudio({
  ui,
  presets,
  chatUiPresets = [],
  profiles = [],
  globalThemeSchema = [],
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
  globalThemeSchema?: StudioSubComponent[]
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
    initialTarget
      ? resolveTargetNode(studioSchema, initialTarget)
      : { kind: 'global_theme', section: 'styles' },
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
    'chat_page::Canvas & Mode': true,
    'chat_page::Messages & Identity': true,
    'chat_page::Agent Activity & Chain': true,
    'chat_page::Responses & Actions': true,
    'chat_page::Embedded Chat Elements': true,
    'chat_page::Rich Artifacts & GenUI': true,
    'chat_page::Planning, Safety & States': true,
    'chat_input::Container & Motion': true,
    'chat_input::Toolbar Controls': true,
    'navigation::Left Sidebar': true,
    'navigation::Right Floating Dock': true,
    'preview_sidebar::Sidebar Shell & Layout': true,
    'preview_sidebar::Tabs & Reader': true,
    'preview_sidebar::Global Integration': true,
    'desktop_titlebar::Titlebar Chrome & Controls': true,
    'desktop_titlebar::Viewport & Zoom': true,
    'foundation::Surfaces, Borders & Spacing': true,
    'foundation::Global Typography': true,
    'foundation::Icons & Glyphs': true,
    'foundation::Controls & Disclosure': true,
    'foundation::Motion & Theme Switch': true,
    'foundation::Overlays & Feedback': true,
    'workspace_views::Dashboard': true,
    'workspace_views::Knowledge Graph': true,
    'workspace_views::Automation & Agents': true,
    'workspace_views::Settings Cards': true,
    'zenko_browser::Window & Overlays': true,
  })

  const [mobileNavOpen, setMobileNavOpen] = useState(false)
  const [previewPrompt, setPreviewPrompt] = useState('Inspect workspace architecture and run tests')
  const [previewDockView, setPreviewDockView] = useState<ActiveView>('chat')
  const [previewTab, setPreviewTab] = useState('overview')
  const [previewAlertOpen, setPreviewAlertOpen] = useState(true)
  const [searchQuery, setSearchQuery] = useState('')
  const [highlightedPath, setHighlightedPath] = useState<string | null>(null)
  const [replayTick, setReplayTick] = useState(0)
  const [profilesOpen, setProfilesOpen] = useState(false)
  const [newProfileName, setNewProfileName] = useState('')
  const [savingProfile, setSavingProfile] = useState(false)
  const [uploadingBgImage, setUploadingBgImage] = useState(false)
  const searchInputRef = useRef<HTMLInputElement>(null)
  const importFileRef = useRef<HTMLInputElement>(null)
  const bgImageInputRef = useRef<HTMLInputElement>(null)

  useEffect(() => {
    setReplayTick((t) => t + 1)
  }, [selected])

  useEffect(() => {
    syncComponentChromeStyleTag(ui.components?.chat_page?.component_chrome)
  }, [ui.components?.chat_page?.component_chrome])

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === '/' && !e.metaKey && !e.ctrlKey && !e.altKey) {
        const tag = (e.target as HTMLElement | null)?.tagName
        if (
          tag !== 'INPUT' &&
          tag !== 'TEXTAREA' &&
          !(e.target as HTMLElement | null)?.isContentEditable
        ) {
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

    for (const sec of GLOBAL_THEME_SECTIONS) {
      const extra =
        sec.id === 'styles'
          ? ZENKO_INBUILT_FLAVORS.map((s) => `${s.label} ${s.tagline} ${s.tags.join(' ')}`).join(' ')
          : sec.id === 'themes'
            ? presets.map((p) => `${p.label} ${p.id}`).join(' ')
            : sec.id === 'fonts'
              ? globalThemeSchema
                  .filter((s) => s.id === 'ui_typeface' || s.id === 'mono_typeface')
                  .flatMap((s) => [s.label, s.description, ...s.controls.map((c) => c.label)])
                  .join(' ')
              : globalThemeSchema
                  .filter((s) => s.id === 'icon_families' || s.id.includes('icon'))
                  .flatMap((s) => [s.label, s.description, ...s.controls.map((c) => c.label)])
                  .join(' ')
      const hay = `${sec.label} ${sec.heading} ${sec.description} ${sec.keywords.join(' ')} ${extra}`.toLowerCase()
      if (matchesAll(hay)) {
        hits.push({
          key: `global_theme::${sec.id}`,
          node: { kind: 'global_theme', section: sec.id },
          title: sec.label,
          breadcrumb: `Global Theme / ${sec.label}`,
          matchedHint: sec.description,
          score: sec.label.toLowerCase().includes(q) ? 102 : 98,
        })
      }
    }

    for (const p of chatUiPresets) {
      const hay = `${p.label} ${p.tagline} ${p.description} ${p.execution_flow_mode}`.toLowerCase()
      if (matchesAll(hay)) {
        hits.push({
          key: `chat_preset::${p.id}`,
          node: { kind: 'component', categoryId: 'chat_page', subId: 'chatcn_mode' },
          title: p.label,
          breadcrumb: 'Chat Page / Agent Working Mode',
          matchedHint: p.tagline,
          score: 96,
        })
      }
    }

    for (const cat of studioSchema) {
      for (const sub of cat.sub_components) {
        if (!isSubVisibleForUi(sub, ui)) continue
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
  }, [searchQuery, globalThemeSchema, studioSchema, presets, chatUiPresets, ui])

  const activeMode: 'dark' | 'light' = ui.mode === 'light' ? 'light' : 'dark'
  const themeTransition = ui.motion.theme_transition || 'circle-blur'

  const flatPages = useMemo<NavNode[]>(() => {
    const pages: NavNode[] = GLOBAL_THEME_SECTIONS.map((sec) => ({
      kind: 'global_theme' as const,
      section: sec.id,
    }))
    for (const cat of studioSchema) {
      for (const sub of cat.sub_components) {
        if (!isSubVisibleForUi(sub, ui)) continue
        pages.push({ kind: 'component', categoryId: cat.id, subId: sub.id })
      }
    }
    return pages
  }, [studioSchema, ui])

  const currentIdx = flatPages.findIndex((p) => {
    if (p.kind !== selected.kind) return false
    if (p.kind === 'global_theme' && selected.kind === 'global_theme') {
      return p.section === selected.section
    }
    if (p.kind === 'component' && selected.kind === 'component') {
      return p.categoryId === selected.categoryId && p.subId === selected.subId
    }
    return false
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
      ? activeCategory.sub_components.find((s) => s.id === selected.subId && isSubVisibleForUi(s, ui)) ||
        activeCategory.sub_components.find((s) => isSubVisibleForUi(s, ui)) ||
        activeCategory.sub_components[0]
      : null

  const activeSubHasModifications = useMemo(
    () => Boolean(activeSub && activeSub.controls.some((c) => isControlModified(ui, c))),
    [activeSub, ui],
  )

  // Split visible controls into:
  // 1) Primary Style Selector (the first `cards` control, unless `chat_style_presets` already owns it)
  // 2) Secondary Customize Properties (borders, backgrounds, radius, toggles, sliders)
  const { primaryStyleControl, customizeControls } = useMemo(() => {
    if (!activeSub) {
      return { primaryStyleControl: null as StudioControl | null, customizeControls: [] as StudioControl[] }
    }
    const visible = activeSub.controls.filter((c) => isControlVisibleForUi(c, ui))
    const firstCardsIdx = visible.findIndex((c) => c.kind === 'cards' && c.options.length > 1)
    if (firstCardsIdx === -1) {
      return { primaryStyleControl: null, customizeControls: visible }
    }
    return {
      primaryStyleControl: visible[firstCardsIdx],
      customizeControls: visible.filter((_, i) => i !== firstCardsIdx),
    }
  }, [activeSub, ui])

  const isReplayable = Boolean(activeSub && REPLAYABLE_PREVIEW_KEYS.has(activeSub.preview))
  const isHoverInteractive = Boolean(
    activeSub && HOVER_INTERACTIVE_PREVIEW_KEYS.has(activeSub.preview),
  )

  const resetActivePage = () => {
    if (!activeSub) return
    onPatchUi((draft) => {
      for (const ctrl of activeSub.controls) {
        if (ctrl.kind === 'icon_overrides') {
          draft.icons.overrides = {}
          continue
        }
        if (ctrl.kind === 'surface_chrome') {
          const key = ctrl.path.split('.').pop()
          if (key && draft.components.chat_page.component_chrome) {
            delete draft.components.chat_page.component_chrome[key]
          }
          continue
        }
        const defVal = getDefaultControlValue(ctrl.path)
        if (defVal !== undefined) {
          setByPath(draft, ctrl.path, structuredClone(defVal))
        }
      }
    })
    setReplayTick((t) => t + 1)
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

  const applyCardOption = (ctrlPath: string, optValue: string, shouldReplay = false) => {
    onPatchUi((draft) => {
      setByPath(draft, ctrlPath, optValue)
      if (ctrlPath === 'components.chat_page.chatcn_composer_variant') {
        if (draft.components.chat_page.component_chrome?.prompt_input) {
          delete draft.components.chat_page.component_chrome.prompt_input
        }
      }
      if (ctrlPath === 'components.chat_page.agent_flow_pillar') {
        const pillar = optValue as AgentFlowPillar
        const allowed = PILLAR_FLOW_MODES[pillar] || PILLAR_FLOW_MODES.chain
        const curFlow = draft.components.chat_page.execution_flow_mode || 'interleaved_chain'
        if (!allowed.includes(curFlow)) {
          draft.components.chat_page.execution_flow_mode =
            PILLAR_DEFAULT_MODE[pillar] || 'interleaved_chain'
        }
      }
      if (ctrlPath === 'components.chat_page.execution_flow_mode') {
        draft.components.chat_page.agent_flow_pillar = derivePillarFromFlowMode(optValue)
      }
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
      if (ctrlPath === 'surface.menu_open_animation') {
        draft.components.chat_page.composer_menu_animation = optValue as any
      }
      if (ctrlPath === 'components.chat_page.composer_menu_animation') {
        draft.surface.menu_open_animation = optValue as any
      }
      if (ctrlPath === 'components.browser.beam_style' && draft.components.browser) {
        draft.components.browser.beam_enabled = optValue !== 'none'
      }
      if (ctrlPath === 'components.browser.cursor_style' && draft.components.browser) {
        draft.components.browser.cursor_enabled = true
      }
    })
    if (
      shouldReplay ||
      ctrlPath === 'surface.menu_open_animation' ||
      ctrlPath === 'components.chat_page.composer_menu_animation' ||
      ctrlPath === 'components.chat_page.composer_focus_style'
    ) {
      setReplayTick((t) => t + 1)
    }
  }

  /** Renders a calm, flat Linear/Apple-Settings style row inside the Customize inspector. */
  const renderCustomizeRow = (ctrl: StudioControl) => {
    const currentVal = getEffectiveControlValue(ui, ctrl.path)
    const isHighlighted = highlightedPath === ctrl.path

    if (ctrl.kind === 'toggle') {
      const checked = Boolean(currentVal)
      return (
        <div
          key={ctrl.path}
          data-studio-control={ctrl.path}
          className={cn(
            'flex items-center justify-between gap-4 px-4 py-3.5 transition-colors',
            isHighlighted && 'bg-[color-mix(in_srgb,var(--accent)_7%,transparent)]',
          )}
        >
          <div className="min-w-0">
            <div className="text-[13px] font-medium text-[var(--fg)]">{ctrl.label}</div>
            <p className="mt-0.5 text-[11.5px] leading-snug text-[var(--muted)]">
              {ctrl.description}
            </p>
          </div>
          <button
            type="button"
            role="switch"
            aria-checked={checked}
            onClick={() => onPatchUi((draft) => setByPath(draft, ctrl.path, !checked))}
            className="relative inline-flex h-5.5 w-10 shrink-0 cursor-pointer items-center rounded-full border transition-colors"
            style={{
              backgroundColor: checked ? 'var(--accent)' : 'var(--bg)',
              borderColor: checked ? 'var(--accent)' : 'var(--border)',
            }}
          >
            <span
              className={cn(
                'inline-block h-3.5 w-3.5 rounded-full bg-white shadow-xs transition-transform',
                checked ? 'translate-x-5' : 'translate-x-1',
              )}
            />
          </button>
        </div>
      )
    }

    if (ctrl.kind === 'cards' && ctrl.path === 'components.chat_page.composer_loader_color_tone') {
      const options = filterControlOptionsForUi(ctrl, ui)
      const chatSlot = ui.components.chat_page
      return (
        <RimLoaderColorPicker
          key={ctrl.path}
          controlPath={ctrl.path}
          label={ctrl.label}
          description={ctrl.description}
          options={options}
          tone={String(currentVal || 'theme_accent')}
          primaryColor={chatSlot.composer_loader_color_primary}
          secondaryColor={chatSlot.composer_loader_color_secondary}
          highlighted={isHighlighted}
          onSelectTone={(nextTone) =>
            onPatchUi((draft) => {
              draft.components.chat_page.composer_loader_color_tone = nextTone as any
              if (nextTone !== 'custom') {
                draft.components.chat_page.composer_loader_color_primary = undefined
                draft.components.chat_page.composer_loader_color_secondary = undefined
              }
            })
          }
          onChangePrimaryColor={(hex) =>
            onPatchUi((draft) => {
              draft.components.chat_page.composer_loader_color_primary = hex
            })
          }
          onChangeSecondaryColor={(hex) =>
            onPatchUi((draft) => {
              draft.components.chat_page.composer_loader_color_secondary = hex
            })
          }
          onReset={() =>
            onPatchUi((draft) => {
              draft.components.chat_page.composer_loader_color_tone = 'theme_accent'
              draft.components.chat_page.composer_loader_color_primary = undefined
              draft.components.chat_page.composer_loader_color_secondary = undefined
            })
          }
        />
      )
    }

    if (ctrl.kind === 'cards' && ctrl.path === 'surface.scrollbar_color') {
      const options = filterControlOptionsForUi(ctrl, ui)
      return (
        <TreeRailColorPicker
          key={ctrl.path}
          controlPath={ctrl.path}
          label={ctrl.label}
          description={ctrl.description}
          options={options}
          tone={String(currentVal || 'theme_accent')}
          customColor={ui.surface.scrollbar_custom_color}
          highlighted={isHighlighted}
          onSelectTone={(nextTone) =>
            onPatchUi((draft) => {
              draft.surface.scrollbar_color = nextTone as any
              if (nextTone !== 'custom') {
                draft.surface.scrollbar_custom_color = ''
              }
            })
          }
          onChangeCustomColor={(hex) =>
            onPatchUi((draft) => {
              draft.surface.scrollbar_custom_color = hex
            })
          }
          onReset={() =>
            onPatchUi((draft) => {
              draft.surface.scrollbar_color = 'theme_accent'
              draft.surface.scrollbar_custom_color = ''
            })
          }
        />
      )
    }

    if (ctrl.kind === 'cards' && ctrl.path === 'components.chat_page.composer_focus_color') {
      const options = filterControlOptionsForUi(ctrl, ui)
      const chatSlot = ui.components.chat_page
      return (
        <RimLoaderColorPicker
          key={ctrl.path}
          controlPath={ctrl.path}
          label={ctrl.label}
          description={ctrl.description}
          options={options}
          tone={String(currentVal || 'theme_accent')}
          primaryColor={chatSlot.composer_focus_custom_color}
          secondaryColor={chatSlot.composer_focus_secondary_color}
          primaryLabel="Primary focus"
          secondaryLabel="Secondary rim"
          highlighted={isHighlighted}
          onSelectTone={(nextTone) =>
            onPatchUi((draft) => {
              draft.components.chat_page.composer_focus_color = nextTone as any
              if (nextTone !== 'custom') {
                draft.components.chat_page.composer_focus_custom_color = undefined
                draft.components.chat_page.composer_focus_secondary_color = undefined
              }
            })
          }
          onChangePrimaryColor={(hex) =>
            onPatchUi((draft) => {
              draft.components.chat_page.composer_focus_custom_color = hex
            })
          }
          onChangeSecondaryColor={(hex) =>
            onPatchUi((draft) => {
              draft.components.chat_page.composer_focus_secondary_color = hex
            })
          }
          onReset={() =>
            onPatchUi((draft) => {
              draft.components.chat_page.composer_focus_color = 'theme_accent'
              draft.components.chat_page.composer_focus_custom_color = undefined
              draft.components.chat_page.composer_focus_secondary_color = undefined
            })
          }
        />
      )
    }

    if (ctrl.kind === 'cards' && ctrl.path === 'components.chat_page.agent_tree_rail_color_tone') {
      const options = filterControlOptionsForUi(ctrl, ui)
      const chatSlot = ui.components.chat_page
      return (
        <TreeRailColorPicker
          key={ctrl.path}
          controlPath={ctrl.path}
          label={ctrl.label}
          description={ctrl.description}
          options={options}
          tone={String(currentVal || 'theme_border')}
          customColor={chatSlot.agent_tree_rail_color}
          highlighted={isHighlighted}
          onSelectTone={(nextTone) =>
            onPatchUi((draft) => {
              draft.components.chat_page.agent_tree_rail_color_tone = nextTone as any
              if (nextTone !== 'custom') {
                draft.components.chat_page.agent_tree_rail_color = undefined
              }
            })
          }
          onChangeCustomColor={(hex) =>
            onPatchUi((draft) => {
              draft.components.chat_page.agent_tree_rail_color = hex
            })
          }
          onReset={() =>
            onPatchUi((draft) => {
              draft.components.chat_page.agent_tree_rail_color_tone = 'theme_border'
              draft.components.chat_page.agent_tree_rail_color = undefined
            })
          }
        />
      )
    }

    if (ctrl.kind === 'cards' && ctrl.path === 'components.chat_page.agent_phase_vocabulary') {
      const options = filterControlOptionsForUi(ctrl, ui)
      const chatSlot = ui.components.chat_page
      const vocabKey = String(currentVal || 'zenko_default')
      const customWords = chatSlot.agent_phase_custom_words || {}
      return (
        <div
          key={ctrl.path}
          data-studio-control={ctrl.path}
          className={cn(
            'flex flex-col gap-3 px-4 py-3.5 transition-colors',
            isHighlighted && 'bg-[color-mix(in_srgb,var(--accent)_7%,transparent)]',
          )}
        >
          <div className="flex flex-col gap-2 sm:flex-row sm:items-start sm:justify-between sm:gap-4">
            <div className="min-w-0 sm:max-w-[46%]">
              <div className="text-[13px] font-medium text-[var(--fg)]">{ctrl.label}</div>
              <p className="mt-0.5 text-[11.5px] leading-snug text-[var(--muted)]">
                {ctrl.description}
              </p>
            </div>
            <div className="flex flex-wrap items-center gap-1 sm:justify-end">
              {options.map((opt) => {
                const active = vocabKey === opt.value
                return (
                  <button
                    key={opt.value}
                    type="button"
                    title={opt.hint}
                    onClick={() => applyCardOption(ctrl.path, opt.value)}
                    className={cn(
                      'cursor-pointer rounded-full border px-2.5 py-1 text-[11.5px] transition-colors duration-150',
                      active
                        ? 'border-[var(--accent)] bg-[color-mix(in_srgb,var(--accent)_13%,var(--bg))] font-medium text-[var(--fg)]'
                        : 'border-transparent bg-transparent text-[var(--muted)] hover:border-[var(--border)] hover:bg-[var(--bg)]/80 hover:text-[var(--fg)]',
                    )}
                  >
                    {opt.label}
                  </button>
                )
              })}
            </div>
          </div>

          {/* Active vocabulary word chips */}
          <div className="flex flex-wrap items-center gap-1.5 rounded-[10px] border border-[var(--border)]/65 bg-[var(--bg)]/55 px-3 py-2">
            {EDITABLE_AGENT_PHASES.map((ph) => (
              <span
                key={ph.key}
                className="inline-flex items-center gap-1 rounded-full border border-[var(--border)]/75 bg-[var(--surface)]/80 px-2 py-0.5 font-mono text-[10.5px] text-[var(--fg)]/88"
              >
                <span className="text-[var(--muted)]">{ph.title}:</span>
                <span style={{ color: 'var(--accent)' }}>{resolvePhaseWord(ph.key, chatSlot)}…</span>
              </span>
            ))}
          </div>

          {/* Custom word editor when Custom Words pack is selected */}
          {vocabKey === 'custom' ? (
            <div className="flex flex-col gap-2.5 rounded-[10px] border border-[var(--border)] bg-[var(--surface)]/55 p-3">
              <div className="flex items-center justify-between gap-2">
                <span className="font-mono text-[10.5px] uppercase tracking-wider text-[var(--muted)]">
                  Custom Live Phase Verbs
                </span>
                <button
                  type="button"
                  onClick={() =>
                    onPatchUi((draft) => {
                      draft.components.chat_page.agent_phase_custom_words = {}
                    })
                  }
                  className="inline-flex cursor-pointer items-center gap-1 rounded px-2 py-0.5 font-mono text-[10.5px] text-[var(--muted)] transition-colors hover:bg-[var(--card)] hover:text-[var(--fg)]"
                >
                  <RotateCcw className="size-3" />
                  Reset words
                </button>
              </div>
              <div className="grid grid-cols-2 gap-2 sm:grid-cols-4">
                {EDITABLE_AGENT_PHASES.map((ph) => (
                  <label key={ph.key} className="flex flex-col gap-1">
                    <span className="font-mono text-[10px] text-[var(--muted)]">{ph.title}</span>
                    <input
                      type="text"
                      value={customWords[ph.key] ?? ''}
                      placeholder={AGENT_PHASE_VOCABULARY_PACKS.zenko_default[ph.key]}
                      onChange={(e) => {
                        const val = e.target.value
                        onPatchUi((draft) => {
                          if (!draft.components.chat_page.agent_phase_custom_words) {
                            draft.components.chat_page.agent_phase_custom_words = {}
                          }
                          if (val.trim()) {
                            draft.components.chat_page.agent_phase_custom_words[ph.key] = val
                          } else {
                            delete draft.components.chat_page.agent_phase_custom_words[ph.key]
                          }
                        })
                      }}
                      className="w-full rounded-[7px] border border-[var(--border)] bg-[var(--bg)] px-2 py-1 font-mono text-[11.5px] text-[var(--fg)] placeholder:text-[var(--muted)]/55 outline-none focus:border-[var(--accent)]"
                    />
                  </label>
                ))}
              </div>
            </div>
          ) : null}
        </div>
      )
    }

    if (ctrl.kind === 'cards' && ctrl.path === 'components.chat_page.chatcn_thinking_loader_dot_tone') {
      const options = filterControlOptionsForUi(ctrl, ui)
      const chatSlot = ui.components.chat_page
      return (
        <LoaderDotColorPicker
          key={ctrl.path}
          controlPath={ctrl.path}
          label={ctrl.label}
          description={ctrl.description}
          options={options}
          tone={String(currentVal || 'theme_accent')}
          activeColor={chatSlot.chatcn_thinking_loader_active_color}
          baseColor={chatSlot.chatcn_thinking_loader_base_color}
          highlighted={isHighlighted}
          onSelectTone={(nextTone) =>
            onPatchUi((draft) => {
              draft.components.chat_page.chatcn_thinking_loader_dot_tone = nextTone as any
              if (nextTone !== 'custom') {
                draft.components.chat_page.chatcn_thinking_loader_active_color = undefined
                draft.components.chat_page.chatcn_thinking_loader_base_color = undefined
              }
            })
          }
          onChangeActiveColor={(hex) =>
            onPatchUi((draft) => {
              draft.components.chat_page.chatcn_thinking_loader_active_color = hex
            })
          }
          onChangeBaseColor={(hex) =>
            onPatchUi((draft) => {
              draft.components.chat_page.chatcn_thinking_loader_base_color = hex
            })
          }
          onReset={() =>
            onPatchUi((draft) => {
              draft.components.chat_page.chatcn_thinking_loader_dot_tone = 'theme_accent'
              draft.components.chat_page.chatcn_thinking_loader_active_color = undefined
              draft.components.chat_page.chatcn_thinking_loader_base_color = undefined
            })
          }
        />
      )
    }

    if (ctrl.kind === 'cards') {
      const options = filterControlOptionsForUi(ctrl, ui)
      const useDropdown = options.length > 6
      return (
        <div
          key={ctrl.path}
          data-studio-control={ctrl.path}
          className={cn(
            'flex flex-col gap-2.5 px-4 py-3.5 transition-colors sm:flex-row sm:items-center sm:justify-between sm:gap-4',
            isHighlighted && 'bg-[color-mix(in_srgb,var(--accent)_7%,transparent)]',
          )}
        >
          <div className="min-w-0 sm:max-w-[44%]">
            <div className="text-[13px] font-medium text-[var(--fg)]">{ctrl.label}</div>
            <p className="mt-0.5 text-[11.5px] leading-snug text-[var(--muted)]">
              {ctrl.description}
            </p>
          </div>

          {useDropdown ? (
            <div className="w-full shrink-0 sm:w-56">
              <ZenkoSelect
                ariaLabel={ctrl.label}
                value={String(currentVal ?? '')}
                options={options.map((o) => ({ value: o.value, label: o.label }))}
                onChange={(val) => applyCardOption(ctrl.path, val)}
              />
            </div>
          ) : (
            <div className="flex flex-wrap items-center gap-1 sm:justify-end">
              {options.map((opt) => {
                const active = String(currentVal) === opt.value
                return (
                  <button
                    key={opt.value}
                    type="button"
                    title={opt.hint}
                    onClick={() => applyCardOption(ctrl.path, opt.value)}
                    className={cn(
                      'cursor-pointer rounded-full border px-2.5 py-1 text-[11.5px] transition-colors duration-150',
                      active
                        ? 'border-[var(--accent)] bg-[color-mix(in_srgb,var(--accent)_13%,var(--bg))] font-medium text-[var(--fg)]'
                        : 'border-transparent bg-transparent text-[var(--muted)] hover:border-[var(--border)] hover:bg-[var(--bg)]/80 hover:text-[var(--fg)]',
                    )}
                  >
                    {opt.label}
                  </button>
                )
              })}
            </div>
          )}
        </div>
      )
    }

    if (ctrl.kind === 'surface_chrome') {
      const key = ctrl.path.split('.').pop() || ''
      const chromeVal = getComponentChrome(ui.components.chat_page, key)
      return (
        <ComponentChromePanel
          key={ctrl.path}
          controlPath={ctrl.path}
          chrome={chromeVal}
          highlighted={isHighlighted}
          onChange={(nextChrome) =>
            onPatchUi((draft) => {
              if (!draft.components.chat_page.component_chrome) {
                draft.components.chat_page.component_chrome = {}
              }
              if (hasCustomChrome(nextChrome)) {
                draft.components.chat_page.component_chrome[key] = nextChrome
              } else {
                delete draft.components.chat_page.component_chrome[key]
              }
            })
          }
        />
      )
    }

    if (ctrl.kind === 'range') {
      const numVal = Number(currentVal ?? ctrl.min ?? 0)
      const step = ctrl.step ?? 1
      const commitVal = (v: number) =>
        onPatchUi((draft) =>
          setByPath(
            draft,
            ctrl.path,
            Number.isInteger(step)
              ? Math.round(v)
              : Number(v.toFixed(step < 0.1 ? 2 : 1)),
          ),
        )
      return (
        <div
          key={ctrl.path}
          data-studio-control={ctrl.path}
          className={cn(
            'flex flex-col gap-2.5 px-4 py-3.5',
            isHighlighted && 'bg-[color-mix(in_srgb,var(--accent)_7%,transparent)]',
          )}
        >
          <div className="flex items-center justify-between gap-3">
            <div className="min-w-0">
              <div className="text-[13px] font-medium text-[var(--fg)]">{ctrl.label}</div>
              <p className="mt-0.5 text-[11.5px] text-[var(--muted)]">{ctrl.description}</p>
            </div>
            <ScrubField
              label=""
              suffix={ctrl.unit}
              size="sm"
              min={ctrl.min ?? 0}
              max={ctrl.max ?? 24}
              step={step}
              value={numVal}
              onChange={commitVal}
            />
          </div>
          <ElasticSlider
            compact
            min={ctrl.min ?? 0}
            max={ctrl.max ?? 24}
            step={step}
            unit={ctrl.unit}
            value={numVal}
            onChange={commitVal}
          />
        </div>
      )
    }

    if (ctrl.kind === 'text' && ctrl.path === 'components.chat_page.background_image_url') {
      const imgUrl = String(currentVal ?? '')
      const handleUploadFile = async (file: File) => {
        if (file.size > 6 * 1024 * 1024) {
          onTestToast?.('Image exceeds 6 MB limit', 'error')
          return
        }
        setUploadingBgImage(true)
        try {
          const dataUrl = await new Promise<string>((resolve, reject) => {
            const reader = new FileReader()
            reader.onload = () => resolve(String(reader.result || ''))
            reader.onerror = () => reject(new Error('Failed to read image file'))
            reader.readAsDataURL(file)
          })
          const res = await api<{ url: string }>('/api/ui/background-image', {
            method: 'POST',
            body: JSON.stringify({ filename: file.name, data_base64: dataUrl }),
          })
          if (res?.url) {
            onPatchUi((draft) => {
              draft.components.chat_page.background_skin = 'custom_image'
              draft.components.chat_page.background_image_url = res.url
            })
            onTestToast?.('Uploaded chat background image', 'success')
          }
        } catch (e: any) {
          onTestToast?.(e?.message || 'Failed to upload background image', 'error')
        } finally {
          setUploadingBgImage(false)
        }
      }
      return (
        <div
          key={ctrl.path}
          data-studio-control={ctrl.path}
          data-slot="chat-bg-image-uploader"
          className={cn(
            'flex flex-col gap-3 px-4 py-3.5',
            isHighlighted && 'bg-[color-mix(in_srgb,var(--accent)_7%,transparent)]',
          )}
        >
          <div className="flex flex-wrap items-center justify-between gap-3">
            <div className="min-w-0 flex-1">
              <div className="text-[13px] font-medium text-[var(--fg)]">{ctrl.label}</div>
              <p className="mt-0.5 text-[11.5px] leading-snug text-[var(--muted)]">
                {ctrl.description}
              </p>
            </div>
            <div className="flex items-center gap-1.5">
              <input
                ref={bgImageInputRef}
                type="file"
                accept="image/png,image/jpeg,image/webp,image/gif,image/avif"
                className="hidden"
                onChange={(e) => {
                  const file = e.target.files?.[0]
                  if (file) void handleUploadFile(file)
                  e.target.value = ''
                }}
              />
              <button
                type="button"
                disabled={uploadingBgImage}
                onClick={() => bgImageInputRef.current?.click()}
                className="inline-flex h-8 cursor-pointer items-center gap-1.5 rounded-[var(--radius-sm)] border border-[var(--accent)]/45 bg-[color-mix(in_srgb,var(--accent)_10%,var(--surface))] px-3 text-[11.5px] font-medium text-[var(--fg)] transition-colors hover:border-[var(--accent)] disabled:opacity-50"
              >
                <Upload className="size-3.5 text-[var(--accent)]" />
                <span>{uploadingBgImage ? 'Uploading…' : 'Upload Image'}</span>
              </button>
              {imgUrl ? (
                <button
                  type="button"
                  onClick={() =>
                    onPatchUi((draft) => {
                      draft.components.chat_page.background_image_url = ''
                    })
                  }
                  className="inline-flex h-8 cursor-pointer items-center gap-1 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)] px-2.5 text-[11.5px] text-[var(--muted)] transition-colors hover:text-[var(--fg)]"
                >
                  <X className="size-3" />
                  <span>Clear</span>
                </button>
              ) : null}
            </div>
          </div>

          <div className="flex items-center gap-2.5">
            {imgUrl ? (
              <div className="h-9 w-14 shrink-0 overflow-hidden rounded-lg border border-[var(--border)] bg-[var(--bg)]">
                <img
                  src={imgUrl}
                  alt="Chat background preview"
                  className="h-full w-full object-cover"
                />
              </div>
            ) : (
              <div className="grid h-9 w-14 shrink-0 place-items-center rounded-lg border border-dashed border-[var(--border)] bg-[var(--bg)] text-[var(--muted)]/70">
                <ImageIcon className="size-4" />
              </div>
            )}
            <div className="relative flex min-w-0 flex-1 items-center">
              <input
                type="text"
                aria-label="Custom background image URL"
                value={imgUrl}
                placeholder="Upload from device or paste https://… image URL"
                onChange={(e) => {
                  const next = e.target.value
                  onPatchUi((draft) => {
                    draft.components.chat_page.background_image_url = next
                    if (next.trim()) draft.components.chat_page.background_skin = 'custom_image'
                  })
                }}
                className="w-full rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)] px-2.5 py-1.5 pr-7 font-mono text-[11.5px] text-[var(--fg)] placeholder:text-[var(--muted)]/60 transition-colors outline-none focus:border-[var(--accent)]"
              />
              {imgUrl.length > 0 ? (
                <button
                  type="button"
                  aria-label="Clear image URL"
                  onClick={() =>
                    onPatchUi((draft) => {
                      draft.components.chat_page.background_image_url = ''
                    })
                  }
                  className="absolute right-1.5 inline-flex size-5 cursor-pointer items-center justify-center rounded text-[var(--muted)] transition-colors hover:bg-[var(--card)] hover:text-[var(--fg)]"
                >
                  <X className="size-3" />
                </button>
              ) : null}
            </div>
          </div>
        </div>
      )
    }

    if (ctrl.kind === 'text') {
      const textVal = String(currentVal ?? '')
      return (
        <div
          key={ctrl.path}
          data-studio-control={ctrl.path}
          className={cn(
            'flex flex-col gap-2.5 px-4 py-3.5 sm:flex-row sm:items-center sm:justify-between sm:gap-4',
            isHighlighted && 'bg-[color-mix(in_srgb,var(--accent)_7%,transparent)]',
          )}
        >
          <div className="min-w-0 sm:max-w-[46%]">
            <div className="text-[13px] font-medium text-[var(--fg)]">{ctrl.label}</div>
            <p className="mt-0.5 text-[11.5px] leading-snug text-[var(--muted)]">
              {ctrl.description}
            </p>
          </div>
          <div className="relative flex w-full shrink-0 items-center sm:w-64">
            <input
              type="text"
              aria-label={ctrl.label}
              value={textVal}
              placeholder={ctrl.unit || 'Enter custom text…'}
              onChange={(e) => {
                const next = e.target.value
                onPatchUi((draft) => setByPath(draft, ctrl.path, next))
              }}
              className="w-full rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)] px-2.5 py-1.5 pr-7 text-[12px] text-[var(--fg)] placeholder:text-[var(--muted)]/60 transition-colors outline-none focus:border-[var(--accent)]"
            />
            {textVal.length > 0 ? (
              <button
                type="button"
                aria-label={`Clear ${ctrl.label}`}
                onClick={() => onPatchUi((draft) => setByPath(draft, ctrl.path, ''))}
                className="absolute right-1.5 inline-flex size-5 cursor-pointer items-center justify-center rounded text-[var(--muted)] transition-colors hover:bg-[var(--card)] hover:text-[var(--fg)]"
              >
                <X className="size-3" />
              </button>
            ) : null}
          </div>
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
        <div key={ctrl.path} className="flex flex-col gap-3 px-4 py-3.5">
          <div>
            <div className="text-[13px] font-medium text-[var(--fg)]">{ctrl.label}</div>
            <p className="text-[11.5px] text-[var(--muted)]">{ctrl.description}</p>
          </div>
          <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
            {(['grid', 'chat', 'terminal', 'palette'] as const).map((slot) => (
              <div
                key={slot}
                className="flex flex-col gap-1.5 rounded-xl border border-[var(--border)]/70 bg-[var(--bg)]/70 p-2.5 text-[11.5px]"
              >
                <span className="flex items-center gap-1.5 font-medium capitalize text-[var(--fg)]">
                  <ZenkoIcon slot={slot} icons={ui.icons} size={13.5} /> {slot} slot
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

  const previewContext = {
    ui,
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
    replayTick,
    onTestToast,
    onPatchUi,
  }

  /** Renders the serene single Hero Showcase Canvas (inspired by ultra-minimal dark-room stages). */
  const renderHeroShowcase = () => {
    if (!activeCategory || !activeSub) return null

    return (
      <div className="relative flex min-h-[280px] w-full flex-col items-center justify-center overflow-hidden rounded-2xl border border-[var(--border)]/55 bg-[var(--surface)]/72 px-6 py-10 sm:min-h-[320px] sm:px-10 sm:py-12">
        {/* Quiet floating Replay pill ONLY for play-once animated components */}
        {isReplayable && (
          <button
            type="button"
            onClick={() => setReplayTick((t) => t + 1)}
            className="absolute right-3.5 top-3.5 z-10 inline-flex cursor-pointer items-center gap-1.5 rounded-full border border-[var(--border)]/70 bg-[var(--bg)]/80 px-2.5 py-1 font-mono text-[10.5px] text-[var(--muted)] backdrop-blur-sm transition-all duration-150 hover:border-[var(--accent)]/55 hover:text-[var(--fg)] active:scale-95"
            title="Replay component animation"
          >
            <RotateCcw size={11} />
            <span>Replay</span>
          </button>
        )}

        {/* Full Real Component Stage */}
        <AnimatePresence mode="wait" initial={false}>
          <motion.div
            key={previewAnimKey}
            initial={reduce ? { opacity: 1 } : { opacity: 0, y: 5 }}
            animate={{ opacity: 1, y: 0 }}
            exit={reduce ? { opacity: 0 } : { opacity: 0, y: -4 }}
            transition={{ duration: reduce ? 0 : 0.16, ease: EASE_OUT }}
            className="flex w-full items-center justify-center"
          >
            {renderStudioPreview(activeSub.preview, previewContext)}
          </motion.div>
        </AnimatePresence>

        {/* Quiet micro-caption for hover-only interactive components */}
        {isHoverInteractive && (
          <div className="pointer-events-none absolute bottom-3 left-1/2 -translate-x-1/2 font-mono text-[10px] text-[var(--muted)]/55">
            Hover or click to test motion
          </div>
        )}
      </div>
    )
  }

  /** Renders a category's hierarchical tree in the quiet left navigation rail (pillar-aware). */
  const renderCategoryTree = (cat: StudioCategory) => {
    const visibleSubs = cat.sub_components.filter((sub) => isSubVisibleForUi(sub, ui))
    const entries = buildCategoryHierarchy(visibleSubs)
    return (
      <div className="flex flex-col gap-0.5 border-l border-[var(--border)]/65 pl-2.5">
        {entries.map((entry) => {
          if (entry.kind === 'leaf') {
            const sub = entry.sub
            const isSubActive =
              selected.kind === 'component' &&
              selected.categoryId === cat.id &&
              selected.subId === sub.id
            return (
              <button
                key={sub.id}
                type="button"
                onClick={() => selectSubComponent(cat.id, sub)}
                className={cn(
                  'flex w-full cursor-pointer items-center justify-between gap-1.5 rounded-md px-2 py-1 text-left text-[12px] transition-colors',
                  isSubActive
                    ? 'bg-[var(--surface)] font-medium text-[var(--fg)]'
                    : 'text-[var(--muted)] hover:text-[var(--fg)]',
                )}
              >
                <span className="truncate">{sub.label}</span>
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
                  'flex w-full cursor-pointer items-center justify-between rounded-md px-2 py-1 text-left text-[11px] font-medium transition-colors',
                  groupHasActive
                    ? 'text-[var(--fg)]'
                    : 'text-[var(--muted)]/75 hover:text-[var(--fg)]',
                )}
              >
                <span className="truncate">{entry.name}</span>
                <ChevronRight
                  size={11}
                  className={cn(
                    'shrink-0 text-[var(--muted)] transition-transform duration-150',
                    isGroupOpen && 'rotate-90',
                  )}
                />
              </button>
              {isGroupOpen && (
                <div className="ml-2 mt-0.5 flex flex-col gap-0.5 border-l border-[var(--border)]/55 pl-2">
                  {entry.items.map((sub) => {
                    const isSubActive =
                      selected.kind === 'component' &&
                      selected.categoryId === cat.id &&
                      selected.subId === sub.id
                    return (
                      <button
                        key={sub.id}
                        type="button"
                        onClick={() => selectSubComponent(cat.id, sub)}
                        className={cn(
                          'flex w-full cursor-pointer items-center justify-between gap-1.5 rounded-md px-2 py-1 text-left text-[11.5px] transition-colors',
                          isSubActive
                            ? 'bg-[var(--surface)] font-medium text-[var(--accent)]'
                            : 'text-[var(--muted)] hover:text-[var(--fg)]',
                        )}
                      >
                        <span className="truncate">{sub.label}</span>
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

  // Active option hint beneath the primary Style selector pills
  const primaryStyleOptions = useMemo(
    () => (primaryStyleControl ? filterControlOptionsForUi(primaryStyleControl, ui) : []),
    [primaryStyleControl, ui],
  )
  const activeStyleHint = useMemo(() => {
    if (!primaryStyleControl) return ''
    const cur = String(getEffectiveControlValue(ui, primaryStyleControl.path) ?? '')
    return primaryStyleOptions.find((o) => o.value === cur)?.hint || ''
  }, [primaryStyleControl, primaryStyleOptions, ui])

  const activePresetHint = useMemo(() => {
    const active = chatUiPresets.find(
      (p) => p.id === ui.components.chat_page.chat_style_preset,
    )
    return active ? `${active.tagline} — ${active.description}` : ''
  }, [chatUiPresets, ui.components.chat_page.chat_style_preset])

  const activeGlobalMeta =
    selected.kind === 'global_theme'
      ? GLOBAL_THEME_SECTIONS.find((s) => s.id === selected.section) || GLOBAL_THEME_SECTIONS[0]
      : null

  const fontGlobalSchema = useMemo(
    () =>
      globalThemeSchema.filter(
        (s) => s.id === 'ui_typeface' || s.id === 'mono_typeface' || s.id.includes('font'),
      ),
    [globalThemeSchema],
  )
  const iconGlobalSchema = useMemo(
    () =>
      globalThemeSchema.filter(
        (s) => s.id === 'icon_families' || s.id.includes('icon'),
      ),
    [globalThemeSchema],
  )

  const stageBody = (
    <div className="mx-auto flex w-full max-w-[780px] flex-col gap-7">
      {/* Quiet Minimal Page Header (matches clean editorial showcase rhythm) */}
      <div className="flex flex-wrap items-start justify-between gap-4 md:pr-20">
        <div className="min-w-0">
          {selected.kind === 'global_theme' && activeGlobalMeta && (
            <div className="mb-1.5 font-mono text-[10.5px] text-[var(--muted)]/75">
              Global Theme / {activeGlobalMeta.label}
            </div>
          )}
          {selected.kind === 'component' && activeCategory && activeSub && (
            <div className="mb-1.5 font-mono text-[10.5px] text-[var(--muted)]/75">
              {activeCategory.label}
              {activeSub.group ? ` / ${activeSub.group}` : ''}
            </div>
          )}
          <h1
            className="text-[24px] font-semibold tracking-[-0.03em] text-[var(--fg)] sm:text-[26px]"
            style={{ fontFamily: 'var(--font-display)' }}
          >
            {selected.kind === 'global_theme'
              ? activeGlobalMeta?.heading || 'Global Theme'
              : activeSub?.label || activeCategory?.label || 'Component'}
          </h1>
          <p className="mt-1 max-w-xl text-[13.5px] leading-relaxed text-[var(--muted)]">
            {selected.kind === 'global_theme'
              ? activeGlobalMeta?.description
              : activeSub?.description || activeCategory?.description}
          </p>
        </div>

        <div className="flex items-center gap-1">
          {selected.kind === 'component' && activeSubHasModifications && (
            <ZenkoTooltip label="Reset this component to defaults" side="bottom">
              <button
                type="button"
                onClick={resetActivePage}
                className="inline-flex h-8 cursor-pointer items-center gap-1 rounded-full border border-[var(--border)]/80 bg-[var(--surface)]/70 px-3 text-[11.5px] text-[var(--muted)] transition-colors hover:border-[var(--border-strong)] hover:text-[var(--fg)]"
              >
                <RotateCcw size={11.5} /> Reset
              </button>
            </ZenkoTooltip>
          )}
          {selected.kind === 'global_theme' && selected.section === 'styles' && (
            <ZenkoTooltip label="Restore Zenko Signature default flavor" side="bottom">
              <button
                type="button"
                onClick={() => {
                  const next = normalizeUiCustomization(
                    applyZenkoFlavor(ui, 'zenko_signature', presets),
                  )
                  onReplaceUi?.(next)
                  onTestToast?.('Restored Zenko Signature default flavor', 'info')
                }}
                className="inline-flex h-8 cursor-pointer items-center gap-1 rounded-full border border-[var(--border)]/80 bg-[var(--surface)]/70 px-3 text-[11.5px] text-[var(--muted)] transition-colors hover:border-[var(--border-strong)] hover:text-[var(--fg)]"
              >
                <RotateCcw size={11.5} /> Reset
              </button>
            </ZenkoTooltip>
          )}
          {selected.kind === 'global_theme' && selected.section === 'themes' && (
            <ZenkoTooltip label="Reset global theme to Warm Terracotta" side="bottom">
              <button
                type="button"
                onClick={() => onSelectPreset('warm_terracotta', 'dark')}
                className="inline-flex h-8 cursor-pointer items-center gap-1 rounded-full border border-[var(--border)]/80 bg-[var(--surface)]/70 px-3 text-[11.5px] text-[var(--muted)] transition-colors hover:border-[var(--border-strong)] hover:text-[var(--fg)]"
              >
                <RotateCcw size={11.5} /> Reset
              </button>
            </ZenkoTooltip>
          )}
          {selected.kind === 'global_theme' && selected.section === 'fonts' && (
            <ZenkoTooltip label="Reset fonts to Zenko default" side="bottom">
              <button
                type="button"
                onClick={() =>
                  onPatchUi((draft) => {
                    draft.typography = {
                      ...draft.typography,
                      ui_font: 'obel_mono',
                      mono_font: 'jetbrains',
                      base_size_px: 14,
                      custom_ui_font: '',
                      custom_mono_font: '',
                    }
                  })
                }
                className="inline-flex h-8 cursor-pointer items-center gap-1 rounded-full border border-[var(--border)]/80 bg-[var(--surface)]/70 px-3 text-[11.5px] text-[var(--muted)] transition-colors hover:border-[var(--border-strong)] hover:text-[var(--fg)]"
              >
                <RotateCcw size={11.5} /> Reset
              </button>
            </ZenkoTooltip>
          )}
          {selected.kind === 'global_theme' && selected.section === 'icons' && (
            <ZenkoTooltip label="Reset icons to Zenko default" side="bottom">
              <button
                type="button"
                onClick={() =>
                  onPatchUi((draft) => {
                    draft.icons = {
                      pack: 'itshover',
                      style: 'outline',
                      stroke_width: 1.75,
                      size_px: 16,
                      overrides: {},
                    }
                  })
                }
                className="inline-flex h-8 cursor-pointer items-center gap-1 rounded-full border border-[var(--border)]/80 bg-[var(--surface)]/70 px-3 text-[11.5px] text-[var(--muted)] transition-colors hover:border-[var(--border-strong)] hover:text-[var(--fg)]"
              >
                <RotateCcw size={11.5} /> Reset
              </button>
            </ZenkoTooltip>
          )}
          <ZenkoTooltip label="Previous component" side="bottom">
            <button
              type="button"
              onClick={() => goStep(-1)}
              aria-label="Previous component"
              className="grid h-8 w-8 cursor-pointer place-items-center rounded-full border border-transparent text-[var(--muted)] transition-colors hover:border-[var(--border)] hover:bg-[var(--surface)] hover:text-[var(--fg)]"
            >
              <ArrowLeft size={13.5} />
            </button>
          </ZenkoTooltip>
          <ZenkoTooltip label="Next component" side="bottom">
            <button
              type="button"
              onClick={() => goStep(1)}
              aria-label="Next component"
              className="grid h-8 w-8 cursor-pointer place-items-center rounded-full border border-transparent text-[var(--muted)] transition-colors hover:border-[var(--border)] hover:bg-[var(--surface)] hover:text-[var(--fg)]"
            >
              <ArrowRight size={13.5} />
            </button>
          </ZenkoTooltip>
        </div>
      </div>

      {/* GLOBAL THEME — SEPARATED PAGES: Inbuilt Zenko Flavors | Themes & Colors | Fonts | Icons */}
      {selected.kind === 'global_theme' && selected.section === 'styles' && (
        <div className="flex flex-col gap-6" data-global-section="styles">
          <section
            data-slot="zenko-inbuilt-flavors"
            className="flex flex-col gap-4 rounded-2xl border border-[var(--border)]/65 bg-[var(--surface)]/45 p-5"
          >
            <div className="flex flex-wrap items-start justify-between gap-2">
              <div>
                <div className="flex items-center gap-2 text-[14px] font-semibold text-[var(--fg)]">
                  <Sparkles size={14} style={{ color: 'var(--accent)' }} />
                  <span>Curated Zenko Flavors</span>
                </div>
                <p className="mt-0.5 text-[12px] text-[var(--muted)]">
                  Switch your workspace components, composer shell, typography &amp; motion in one click — always keeping your active theme colors intact.
                </p>
              </div>
              <div className="flex items-center gap-2">
                <span className="rounded-full border border-[var(--border)]/75 bg-[var(--bg)]/60 px-2.5 py-0.5 font-mono text-[10px] text-[var(--muted)]">
                  Keeps active theme colors
                </span>
                <span className="font-mono text-[10.5px] text-[var(--muted)]/75">
                  {ZENKO_INBUILT_FLAVORS.length} flavors
                </span>
              </div>
            </div>

            <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2 lg:grid-cols-3">
              {ZENKO_INBUILT_FLAVORS.map((flavor) => {
                const isActive = (ui.zenko_style_preset || 'zenko_signature') === flavor.id
                return (
                  <button
                    key={flavor.id}
                    type="button"
                    data-slot="zenko-inbuilt-flavor-card"
                    data-flavor-id={flavor.id}
                    data-style-id={flavor.id}
                    data-active={isActive ? 'true' : undefined}
                    onClick={() => {
                      const next = normalizeUiCustomization(
                        applyZenkoFlavor(ui, flavor.id, presets),
                      )
                      onReplaceUi?.(next)
                      onTestToast?.(`Applied "${flavor.label}" flavor`, 'success')
                    }}
                    className={cn(
                      'group flex cursor-pointer flex-col gap-2.5 rounded-xl border p-3.5 text-left transition-all',
                      isActive
                        ? 'border-[var(--accent)] bg-[color-mix(in_srgb,var(--accent)_10%,var(--card))] shadow-sm'
                        : 'border-[var(--border)]/80 bg-[var(--bg)]/60 hover:border-[var(--border-strong)] hover:bg-[var(--card)]/70',
                    )}
                  >
                    <div className="flex items-center justify-between gap-1.5">
                      <div className="flex min-w-0 items-center gap-1.5">
                        <span
                          aria-hidden="true"
                          className="inline-flex shrink-0 items-center gap-1 rounded-full border border-[var(--border)]/80 bg-[var(--surface)] p-1"
                        >
                          <span
                            className="size-2 rounded-full border border-[var(--border)]"
                            style={{ backgroundColor: 'var(--bg)' }}
                          />
                          <span
                            className="size-2 rounded-full border border-[var(--border)]"
                            style={{ backgroundColor: 'var(--surface)' }}
                          />
                          <span
                            className="size-2 rounded-full"
                            style={{ backgroundColor: 'var(--accent)' }}
                          />
                        </span>
                        <span className="truncate text-[12px] font-semibold text-[var(--fg)]">
                          {flavor.label}
                        </span>
                      </div>
                      {isActive ? (
                        <span className="inline-flex shrink-0 items-center gap-0.5 rounded-full bg-[var(--accent)]/15 px-1.5 py-0.5 font-mono text-[9.5px] font-medium text-[var(--accent)]">
                          <Check size={9.5} /> Active
                        </span>
                      ) : flavor.badge ? (
                        <span className="shrink-0 rounded-full border border-[var(--border)] px-1.5 py-0.5 font-mono text-[9.5px] text-[var(--muted)]">
                          {flavor.badge}
                        </span>
                      ) : null}
                    </div>
                    <p className="line-clamp-2 text-[11.5px] leading-relaxed text-[var(--muted)]">
                      {flavor.tagline}
                    </p>
                    <div className="mt-auto flex flex-wrap gap-1 pt-0.5">
                      {flavor.tags.map((tag) => (
                        <span
                          key={tag}
                          className="rounded-md border border-[var(--border)]/70 bg-[var(--surface)]/75 px-1.5 py-0.5 font-mono text-[9.5px] text-[var(--muted)]"
                        >
                          {tag}
                        </span>
                      ))}
                    </div>
                  </button>
                )
              })}
            </div>
          </section>
        </div>
      )}

      {selected.kind === 'global_theme' && selected.section === 'themes' && (
        <div className="flex flex-col gap-6" data-global-section="themes">
          <div className="flex flex-wrap items-center justify-between gap-3">
            <div className="flex items-center gap-2 text-[12px] text-[var(--muted)]">
              <ThemeToggle
                mode={activeMode}
                variant={themeTransition}
                start="top-left"
                onToggle={toggleMode}
                className="h-8 w-8 rounded-full border border-[var(--border)] bg-[var(--surface)] text-[var(--fg)] hover:border-[var(--accent)]/50"
                iconClassName="size-3.5"
              />
              <div
                role="group"
                aria-label="Preview and apply color mode"
                className="inline-flex items-center rounded-full border border-[var(--border)] bg-[var(--surface)] p-0.5 text-[11px]"
              >
                {(['dark', 'light'] as const).map((m) => (
                  <button
                    key={m}
                    type="button"
                    aria-pressed={activeMode === m}
                    onClick={() => onSelectPreset(ui.preset_id || 'zenko_vermilion', m)}
                    className={cn(
                      'cursor-pointer rounded-full px-2.5 py-0.5 capitalize transition-colors',
                      activeMode === m
                        ? 'bg-[var(--card)] font-medium text-[var(--fg)]'
                        : 'text-[var(--muted)] hover:text-[var(--fg)]',
                    )}
                  >
                    {m}
                  </button>
                ))}
              </div>
            </div>
            <button
              type="button"
              onClick={() => {
                const cat = studioSchema.find((c) => c.id === 'chat_page')
                const sub = cat?.sub_components.find((s) => s.id === 'chatcn_mode')
                if (cat && sub) selectSubComponent(cat.id, sub)
              }}
              className="inline-flex cursor-pointer items-center gap-1.5 rounded-full border border-[var(--border)] bg-[var(--surface)]/75 px-3 py-1 text-[11.5px] text-[var(--muted)] transition-colors hover:border-[var(--accent)]/50 hover:text-[var(--fg)]"
            >
              <Sparkles size={11.5} className="text-[var(--accent)]" />
              <span>Chat Page Modes</span>
            </button>
          </div>

          <ThemeSelector
            themes={presets}
            value={ui.preset_id}
            mode={activeMode}
            onChange={onSelectPreset}
          />

          <div className="flex flex-col gap-5 rounded-2xl border border-[var(--border)]/65 bg-[var(--surface)]/45 p-5">
            <div className="flex flex-wrap items-start justify-between gap-3">
              <div>
                <div className="flex items-center gap-2 text-[14px] font-semibold text-[var(--fg)]">
                  <Sliders size={14} style={{ color: 'var(--accent)' }} />
                  <span>Custom 60/30/10 Palette</span>
                </div>
                <p className="mt-0.5 text-[12px] text-[var(--muted)]">
                  Fine-tune your single accent or canvas tokens — all components inherit automatically.
                </p>
              </div>
              <button
                type="button"
                onClick={() => onSelectPreset(ui.preset_id || 'warm_terracotta', activeMode)}
                className="inline-flex cursor-pointer items-center gap-1 rounded-full border border-[var(--border)] bg-[var(--bg)] px-2.5 py-1 text-[11px] text-[var(--muted)] hover:text-[var(--fg)]"
              >
                <RotateCcw size={11} /> Restore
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
              <ColorSelectorLabel className="mb-2 text-[11.5px] text-[var(--muted)]">
                Quick Accent
              </ColorSelectorLabel>
              <ColorSelectorList className="gap-2">
                {CURATED_ACCENT_SWATCHES.map((swatch) => (
                  <ColorSelectorItem
                    key={swatch.id}
                    value={swatch.id}
                    color={swatch.color}
                    label={swatch.label}
                    className="size-8 border-[var(--border)] bg-[var(--card)]"
                  />
                ))}
              </ColorSelectorList>
            </ColorSelector>

            <div className="grid grid-cols-1 gap-2.5 border-t border-[var(--border)]/55 pt-4 sm:grid-cols-2 lg:grid-cols-4">
              {CUSTOM_COLOR_SLOTS.map((slot) => (
                <div
                  key={slot.key}
                  className="relative flex flex-col gap-1.5 rounded-xl border border-[var(--border)]/65 bg-[var(--bg)]/70 p-2.5 focus-within:z-30"
                >
                  <div>
                    <div className="text-[11.5px] font-medium text-[var(--fg)]">{slot.label}</div>
                    <div className="text-[10px] text-[var(--muted)]">{slot.hint}</div>
                  </div>
                  <ColorPicker
                    value={ui.colors[slot.key]}
                    alpha={false}
                    onValueChange={(hex) => applyColorToken(slot, hex)}
                    aria-label={slot.label}
                  >
                    <ColorPickerTrigger className="h-8 w-full justify-start border-[var(--border)] bg-[var(--surface)] text-[11.5px]" />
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

      {selected.kind === 'global_theme' && selected.section === 'fonts' && (
        <div className="flex flex-col gap-6" data-global-section="fonts">
          {fontGlobalSchema.map((sub) => (
            <section
              key={sub.id}
              className="flex flex-col gap-4 rounded-2xl border border-[var(--border)]/65 bg-[var(--surface)]/45 p-5"
            >
              <div>
                <div className="text-[14px] font-semibold text-[var(--fg)]">{sub.label}</div>
                <p className="mt-0.5 text-[12px] text-[var(--muted)]">{sub.description}</p>
              </div>
              <div className="flex w-full items-center justify-center overflow-hidden rounded-xl border border-[var(--border)]/50 bg-[var(--bg)]/70 p-4">
                {renderStudioPreview(sub.preview, previewContext)}
              </div>
              <div className="divide-y divide-[var(--border)]/50 overflow-hidden rounded-xl border border-[var(--border)]/60 bg-[var(--bg)]/50">
                {sub.controls.map((ctrl) => renderCustomizeRow(ctrl))}
              </div>
              {sub.id === 'ui_typeface' && (
                <CustomFontStudio
                  typography={ui.typography}
                  onPatchTypography={(mutator) =>
                    onPatchUi((draft) => {
                      mutator(draft.typography)
                    })
                  }
                />
              )}
            </section>
          ))}
        </div>
      )}

      {selected.kind === 'global_theme' && selected.section === 'icons' && (
        <div className="flex flex-col gap-6" data-global-section="icons">
          {iconGlobalSchema.map((sub) => (
            <section
              key={sub.id}
              className="flex flex-col gap-4 rounded-2xl border border-[var(--border)]/65 bg-[var(--surface)]/45 p-5"
            >
              <div>
                <div className="text-[14px] font-semibold text-[var(--fg)]">{sub.label}</div>
                <p className="mt-0.5 text-[12px] text-[var(--muted)]">{sub.description}</p>
              </div>
              <div className="flex w-full items-center justify-center overflow-hidden rounded-xl border border-[var(--border)]/50 bg-[var(--bg)]/70 p-4">
                {renderStudioPreview(sub.preview, previewContext)}
              </div>
              <div className="divide-y divide-[var(--border)]/50 overflow-hidden rounded-xl border border-[var(--border)]/60 bg-[var(--bg)]/50">
                {sub.controls.map((ctrl) => renderCustomizeRow(ctrl))}
              </div>
            </section>
          ))}
        </div>
      )}

      {/* COMPONENT SHOWCASE PAGE — 1) Full Hero Showcase -> 2) Minimal Style Selector -> 3) Context-Aware Customize Rows */}
      {selected.kind === 'component' && activeCategory && activeSub && (
        <div className="flex flex-col gap-6">
          {/* 1. Full-Component Hero Showcase Canvas */}
          {renderHeroShowcase()}

          {/* 2A. Prebuilt Chat UI Archetypes Selector (on chat_style_presets) */}
          {activeSub.id === 'chat_style_presets' && chatUiPresets.length > 0 && (
            <section className="flex flex-col gap-2.5">
              <div className="flex items-center justify-between">
                <span className="text-[12px] font-medium text-[var(--muted)]">
                  Chat UI Archetype
                </span>
                <span className="font-mono text-[10.5px] text-[var(--muted)]/60">
                  {chatUiPresets.length} presets
                </span>
              </div>
              <div className="flex flex-wrap gap-2">
                {chatUiPresets.map((preset) => {
                  const isActive = ui.components.chat_page.chat_style_preset === preset.id
                  return (
                    <button
                      key={preset.id}
                      type="button"
                      onClick={() => {
                        onApplyChatPreset?.(preset)
                        setReplayTick((t) => t + 1)
                      }}
                      className={cn(
                        'cursor-pointer rounded-full border px-3.5 py-1.5 text-[12.5px] transition-colors duration-150',
                        isActive
                          ? 'border-[var(--accent)] bg-[color-mix(in_srgb,var(--accent)_13%,var(--surface))] font-medium text-[var(--fg)]'
                          : 'border-[var(--border)]/80 bg-transparent text-[var(--muted)] hover:border-[var(--border-strong)] hover:bg-[var(--surface)]/60 hover:text-[var(--fg)]',
                      )}
                    >
                      {preset.label}
                    </button>
                  )
                })}
              </div>
              {activePresetHint && (
                <p className="text-[12px] text-[var(--muted)]/85">{activePresetHint}</p>
              )}
            </section>
          )}

          {/* 2B. Clean Minimal Primary Style Selector */}
          {primaryStyleControl && (
            <section
              data-studio-control={primaryStyleControl.path}
              className="flex flex-col gap-2.5"
            >
              <div className="flex items-center justify-between">
                <span className="text-[12px] font-medium text-[var(--muted)]">
                  {primaryStyleControl.label}
                </span>
                <span className="font-mono text-[10.5px] text-[var(--muted)]/60">
                  {primaryStyleOptions.length} styles
                </span>
              </div>
              <div className="flex flex-wrap gap-2">
                {primaryStyleOptions.map((opt) => {
                  const isActive =
                    String(getEffectiveControlValue(ui, primaryStyleControl.path)) === opt.value
                  return (
                    <button
                      key={opt.value}
                      type="button"
                      onClick={() => applyCardOption(primaryStyleControl.path, opt.value, true)}
                      className={cn(
                        'cursor-pointer rounded-full border px-3.5 py-1.5 text-[12.5px] transition-colors duration-150',
                        isActive
                          ? 'border-[var(--accent)] bg-[color-mix(in_srgb,var(--accent)_13%,var(--surface))] font-medium text-[var(--fg)]'
                          : 'border-[var(--border)]/80 bg-transparent text-[var(--muted)] hover:border-[var(--border-strong)] hover:bg-[var(--surface)]/60 hover:text-[var(--fg)]',
                      )}
                    >
                      {opt.label}
                    </button>
                  )
                })}
              </div>
              {activeStyleHint && (
                <p className="text-[12px] text-[var(--muted)]/85">{activeStyleHint}</p>
              )}
            </section>
          )}

          {/* 3. Context-Aware Component Customization Inspector (Borders, Backgrounds, Radius, Behavior) */}
          {customizeControls.length > 0 && (
            <section className="flex flex-col gap-2">
              <div className="text-[12px] font-medium text-[var(--muted)]">Customize</div>
              <div className="divide-y divide-[var(--border)]/50 overflow-hidden rounded-2xl border border-[var(--border)]/65 bg-[var(--surface)]/35">
                {customizeControls.map((ctrl) => renderCustomizeRow(ctrl))}
              </div>
            </section>
          )}
        </div>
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

      {/* Quiet Left Hierarchical Component Navigation */}
      <aside
        className={cn(
          'fixed inset-y-0 left-0 z-40 flex w-[262px] max-w-[85vw] shrink-0 flex-col border-r border-[var(--border)]/65 bg-[var(--bg)] transition-transform duration-200 md:static md:translate-x-0',
          mobileNavOpen ? 'translate-x-0 shadow-2xl' : '-translate-x-full',
        )}
      >
        <div className="flex items-center justify-between px-4 py-3.5">
          <button
            type="button"
            onClick={onBackToChat}
            className="inline-flex cursor-pointer items-center gap-1.5 text-[12.5px] font-medium text-[var(--muted)] transition-colors hover:text-[var(--fg)]"
          >
            <ArrowLeft size={13.5} />
            <span>Back to Chat</span>
          </button>
        </div>

        <div className="px-3 pb-2.5">
          <div className="relative flex items-center">
            <Search
              size={12.5}
              className="pointer-events-none absolute left-2.5 z-10 text-[var(--muted)]/80"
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
                    setSelected({ kind: 'global_theme', section: targetNode.section })
                  } else {
                    const cat = studioSchema.find((c) => c.id === targetNode.categoryId)
                    const sub = cat?.sub_components.find((s) => s.id === targetNode.subId)
                    if (cat && sub) selectSubComponent(cat.id, sub)
                  }
                  if (first.controlPath) setHighlightedPath(first.controlPath)
                }
              }}
              placeholder="Search... (/)"
              aria-label="Search Theme Studio settings"
              className="w-full rounded-lg border border-[var(--border)]/70 bg-[var(--surface)]/65 py-1.5 pl-8 pr-7 text-[12px] text-[var(--fg)] placeholder:text-[var(--muted)]/65 transition-colors focus:border-[var(--accent)] focus:outline-none"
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

        <CompactScrollArea className="flex-1" viewportClassName="px-3 py-2 pr-3.5">
          <nav>
            {searchQuery.trim() ? (
              <div className="flex flex-col gap-1">
                <div className="mb-1 flex items-center justify-between px-2 font-mono text-[10px] text-[var(--muted)]">
                  <span>Results ({searchResults.length})</span>
                  <button
                    type="button"
                    onClick={() => setSearchQuery('')}
                    className="cursor-pointer text-[var(--accent)] hover:underline"
                  >
                    Clear
                  </button>
                </div>
                {searchResults.length === 0 ? (
                  <div className="rounded-lg border border-dashed border-[var(--border)] px-3 py-4 text-center text-[11.5px] text-[var(--muted)]">
                    No matching controls.
                  </div>
                ) : (
                  searchResults.map((hit) => (
                    <button
                      key={hit.key}
                      type="button"
                      onClick={() => {
                        const targetNode = hit.node
                        if (targetNode.kind === 'global_theme') {
                          setSelected({ kind: 'global_theme', section: targetNode.section })
                        } else {
                          const cat = studioSchema.find((c) => c.id === targetNode.categoryId)
                          const sub = cat?.sub_components.find((s) => s.id === targetNode.subId)
                          if (cat && sub) selectSubComponent(cat.id, sub)
                        }
                        if (hit.controlPath) setHighlightedPath(hit.controlPath)
                      }}
                      className="flex w-full cursor-pointer flex-col gap-0.5 rounded-lg px-2.5 py-2 text-left transition-colors hover:bg-[var(--surface)]"
                    >
                      <span className="text-[12.5px] font-medium text-[var(--fg)]">{hit.title}</span>
                      <span className="font-mono text-[10px] text-[var(--muted)]">{hit.breadcrumb}</span>
                    </button>
                  ))
                )}
              </div>
            ) : (
              <>
                <div className="mb-4" data-slot="studio-global-nav">
                  <div className="mb-1 px-2.5 text-[10.5px] font-medium text-[var(--muted)]/75">
                    Global Theme
                  </div>
                  <div className="flex flex-col gap-0.5">
                    {GLOBAL_THEME_SECTIONS.map((sec) => {
                      const isActive =
                        selected.kind === 'global_theme' && selected.section === sec.id
                      const SecIcon =
                        sec.id === 'styles'
                          ? Sparkles
                          : sec.id === 'themes'
                            ? Palette
                            : sec.id === 'fonts'
                              ? TypeIcon
                              : Shapes
                      return (
                        <button
                          key={sec.id}
                          type="button"
                          data-slot={`studio-global-nav-${sec.id}`}
                          onClick={() => {
                            setSelected({ kind: 'global_theme', section: sec.id })
                            setMobileNavOpen(false)
                          }}
                          className={cn(
                            'flex w-full cursor-pointer items-center justify-between rounded-lg px-2.5 py-1.5 text-left text-[12.5px] transition-colors',
                            isActive
                              ? 'bg-[var(--surface)] font-medium text-[var(--fg)]'
                              : 'text-[var(--muted)] hover:bg-[var(--surface)]/60 hover:text-[var(--fg)]',
                          )}
                        >
                          <span className="inline-flex min-w-0 items-center gap-2">
                            <SecIcon
                              size={13}
                              style={{ color: isActive ? 'var(--accent)' : undefined }}
                              className={cn('shrink-0', !isActive && 'text-[var(--muted)]')}
                            />
                            <span className="truncate">{sec.label}</span>
                          </span>
                          {sec.id === 'themes' ? (
                            <span className="font-mono text-[9.5px] uppercase text-[var(--muted)]">
                              {ui.mode}
                            </span>
                          ) : null}
                        </button>
                      )
                    })}
                  </div>
                </div>

                <div>
                  <div className="mb-1 px-2.5 text-[10.5px] font-medium text-[var(--muted)]/75">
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
                        return {
                          id: cat.id,
                          title: (
                            <span
                              className={cn(
                                'text-[12.5px]',
                                isCatActive
                                  ? 'font-semibold text-[var(--fg)]'
                                  : 'font-medium text-[var(--fg)]/80',
                              )}
                            >
                              {cat.label}
                            </span>
                          ),
                          description: renderCategoryTree(cat),
                        }
                      })}
                      classNames={{
                        root: 'gap-0',
                        item: 'rounded-none border-0 border-b border-[var(--border)]/45 bg-transparent shadow-none last:border-b-0',
                        trigger: 'min-h-[36px] gap-2 px-1.5',
                        chevron: 'h-3.5 w-3.5',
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
                        return (
                          <div
                            key={cat.id}
                            className="flex flex-col border-b border-[var(--border)]/45 py-1 last:border-b-0"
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
                                'flex w-full cursor-pointer items-center justify-between rounded-lg px-2.5 py-1.5 text-left text-[12.5px] transition-colors',
                                isCatActive
                                  ? 'bg-[var(--surface)] font-medium text-[var(--fg)]'
                                  : 'text-[var(--fg)]/80 hover:bg-[var(--surface)]/60 hover:text-[var(--fg)]',
                              )}
                            >
                              <span className="truncate">{cat.label}</span>
                              <ChevronDown
                                size={12}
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

        {/* Quiet Saved Profiles & JSON Import/Export Footer */}
        <div className="border-t border-[var(--border)]/60 px-3 py-2.5">
          <button
            type="button"
            onClick={() => setProfilesOpen((v) => !v)}
            className="flex w-full cursor-pointer items-center justify-between rounded-lg px-2 py-1.5 text-[12px] font-medium text-[var(--muted)] transition-colors hover:bg-[var(--surface)] hover:text-[var(--fg)]"
          >
            <span className="inline-flex items-center gap-2">
              <Bookmark size={12.5} style={{ color: 'var(--accent)' }} />
              <span>Profiles ({profiles.length})</span>
            </span>
            <ChevronDown
              size={12}
              className={cn('transition-transform duration-150', profilesOpen && 'rotate-180')}
            />
          </button>

          {profilesOpen && (
            <div className="mt-2 flex flex-col gap-2 rounded-xl border border-[var(--border)]/75 bg-[var(--surface)]/80 p-2.5">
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
                  className="z-btn-primary z-btn-motion grid h-7 w-7 shrink-0 cursor-pointer place-items-center rounded-md border transition-colors disabled:cursor-not-allowed"
                >
                  <Plus size={12.5} />
                </button>
              </form>

              <div className="grid grid-cols-2 gap-1.5 border-t border-[var(--border)]/65 pt-2">
                <button
                  type="button"
                  onClick={handleExportJson}
                  className="inline-flex cursor-pointer items-center justify-center gap-1 rounded-md border border-[var(--border)] bg-[var(--bg)] px-2 py-1 text-[10.5px] text-[var(--fg)] hover:border-[var(--fg)]/25"
                >
                  <Download size={11} /> Export
                </button>
                <button
                  type="button"
                  onClick={() => importFileRef.current?.click()}
                  className="inline-flex cursor-pointer items-center justify-center gap-1 rounded-md border border-[var(--border)] bg-[var(--bg)] px-2 py-1 text-[10.5px] text-[var(--fg)] hover:border-[var(--fg)]/25"
                >
                  <Upload size={11} /> Import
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

      {/* Right Calm Showcase Viewport */}
      <div className="relative flex min-h-0 min-w-0 flex-1 flex-col">
        {/* Subtle Floating Sun / Moon Pill (top-right, desktop) */}
        <div className="pointer-events-none absolute right-5 top-4 z-20 hidden md:flex">
          <button
            type="button"
            onClick={toggleMode}
            aria-label={activeMode === 'light' ? 'Switch to Dark mode' : 'Switch to Light mode'}
            className="pointer-events-auto inline-flex cursor-pointer items-center gap-1 rounded-full border border-[var(--border)]/75 bg-[var(--surface)]/80 p-1 backdrop-blur-md transition-colors hover:border-[var(--border-strong)]"
          >
            <span
              className={cn(
                'grid h-6 w-6 place-items-center rounded-full transition-colors',
                activeMode === 'light'
                  ? 'bg-[var(--card)] text-[var(--fg)] shadow-xs'
                  : 'text-[var(--muted)]/65',
              )}
            >
              <Sun size={12} />
            </span>
            <span
              className={cn(
                'grid h-6 w-6 place-items-center rounded-full transition-colors',
                activeMode === 'dark'
                  ? 'bg-[var(--card)] text-[var(--fg)] shadow-xs'
                  : 'text-[var(--muted)]/65',
              )}
            >
              <Moon size={12} />
            </span>
          </button>
        </div>

        {/* Compact Mobile Top Bar (<md) */}
        <div className="flex items-center justify-between gap-2 border-b border-[var(--border)]/65 bg-[var(--bg)] px-4 py-2.5 md:hidden">
          <div className="flex min-w-0 items-center gap-2">
            <button
              type="button"
              onClick={() => setMobileNavOpen(true)}
              aria-label="Open Studio sections"
              className="grid h-8 w-8 cursor-pointer place-items-center rounded-lg border border-[var(--border)] bg-[var(--surface)] text-[var(--fg)]"
            >
              <PanelLeftOpen size={14.5} />
            </button>
            <span className="truncate text-[13px] font-medium text-[var(--fg)]">
              {selected.kind === 'global_theme' ? 'Color Themes' : activeSub?.label || 'Appearance'}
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
          viewportClassName="px-5 py-9 sm:px-10 sm:py-12"
        >
          {stageBody}
        </CompactScrollArea>
      </div>
    </div>
  )
}
