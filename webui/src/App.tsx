import { Suspense, lazy, useCallback, useEffect, useMemo, useRef, useState, type ComponentProps } from 'react'
import { AnimatePresence, motion } from 'motion/react'
import { X } from 'lucide-react'
import {
  DEFAULT_TOAST_NOTIFICATIONS,
  api,
  applyUiCustomization,
  normalizeUiCustomization,
  resolveGlobalMenuOpenAnimation,
  setByPath,
} from '@/lib/api'
import { resolveComponentChrome } from '@/lib/chrome'
import { SPRING_PANEL } from '@/lib/ease'
import {
  trackThemeTransitionPointer,
  waitForActiveThemeTransition,
} from '@/lib/theme-transitions'
import { AnimatedToastStack as BeuiAnimatedToastStack } from '@/components/beui-kit/components/motion/animated-toast-stack'
import { KnownsAlert, SpectrumToastStack } from '@/components/ui/extra-registry-variants'
import { KryptoniteAlert, KryptoniteToast } from '@/components/kryptonite/KryptoniteKit'
import { RareUiToast } from '@/components/rareui/task-list-and-toast'
import { ChatBackgroundSkin } from '@/components/chat/ChatBackgroundSkin'
import {
  hasAnyActiveComposerDrawerSlot,
  type ComposerDrawerData,
} from '@/components/chat/composer-drawer'
import { appendBoundedTerminal } from '@/lib/terminal'
import type {
  ActiveView,
  ApprovalRecord,
  BackgroundJob,
  BootstrapResponse,
  AskUserResolution,
  ChatProject,
  ChatUiStylePreset,
  ClarificationRecord,
  CliAgentStatus,
  DaemonTelemetry,
  HubCategoryMeta,
  LogCategoryMeta,
  LogEntry,
  LspServerDescriptor,
  LspServerRuntimeStatus,
  McpServerStatus,
  ModelInfo,
  OpenAiOAuthStatus,
  OrchestratorStatus,
  PermissionMode,
  PersonaGreetingSnapshot,
  ProviderDescriptor,
  ConciseMode,
  ConciseModeDescriptor,
  QueuedPrompt,
  ReasoningEffort,
  RewindMode,
  RewindReport,
  Session,
  SessionEvent,
  SessionTask,
  SettingsGroupSchema,
  StudioCategory,
  StudioOption,
  StudioSubComponent,
  ToastNotificationsConfig,
  SubagentRecord,
  SubagentRoleDescriptor,
  TaskKindMeta,
  ThemePresetMeta,
  ThinkingLevelDescriptor,
  UiCustomization,
  UiProfile,
  WebSearchProviderDescriptor,
  WorkspaceCheckpoint,
  ZMode,
  ZModeDescriptor,
} from '@/lib/types'
import { cn } from '@/lib/utils'
import { FloatingDock } from '@/components/beui/FloatingDock'
import { DesktopTitlebar } from '@/components/desktop/DesktopTitlebar'
import { ZenkoIconProvider } from '@/components/beui/ZenkoIcon'
import {
  APP_ZOOM_STEP,
  DESKTOP_ZOOM_PRESETS,
  clampAppZoom,
  clampChatZoom,
  isZenkoDesktop,
} from '@/lib/desktop'
import {
  getCachedSession,
  invalidateCachedSession,
  loadSettingsSchemas,
  loadStudioSchemas,
  readBootCache,
  setCachedSession,
  writeBootCache,
} from '@/lib/local-cache'
import { scheduleIdlePrefetch } from '@/lib/view-prefetch'
import {
  getComposerDraft,
  setComposerDraft,
  useComposerDraft,
} from '@/lib/linear-spring'
import {
  Alert as EaseAlert,
  AlertDescription as EaseAlertDescription,
} from '@/components/easeui/alert'
import { Toaster as EaseToaster, toast as easeToast } from '@/components/easeui/toast'
import {
  Alert,
  AlertContent,
  AlertDescription,
  AlertIcon,
} from '@/components/motion/alert'
import {
  CenterMorphModal,
  CenterMorphModalClose,
  CenterMorphModalContent,
} from '@/components/motion/center-morph-modal'
import { ThemeToggle } from '@/components/motion/theme-toggle'
import { CompactScrollArea } from '@/components/ui/CompactScrollArea'
import { TweenlyNotificationFeedItem } from '@/components/ui/TweenlyNotificationFeed'
import { ZenkoTooltipProvider } from '@/components/ui/Tooltip'
import { Sidebar } from '@/components/chat/Sidebar'
import { FloatingModeMenu } from '@/components/chat/FloatingModeMenu'
import { ChatStream, type LiveToolItem } from '@/components/chat/ChatStream'
import { GlobalPreviewProvider, useGlobalPreview } from '@/components/preview/GlobalPreviewContext'
import {
  GlobalFloatingDockGuard,
  GlobalPreviewHost,
} from '@/components/preview/GlobalPreviewHost'
import { useGpuHorizontalGlide } from '@/lib/gpu-flip'
import type { ExecutionTimelineEntry } from '@/components/chat/AgentExecutionChain'
import { PromptComposer } from '@/components/chat/PromptComposer'
import type { ComposerAttachmentItem } from '@/components/assistant-ui/elements/composer-attachments'
import { describeToolActivityToast } from '@/lib/elements'
import { UiStacksMemoryToast, type UiStacksConnectorItem } from '@/components/uistacks'
import {
  ChatCnAgentNotification,
  ChatCnSystemNotice,
} from '@/components/chatcn'

const LoginGate = lazy(() =>
  import('@/components/views/LoginGate').then((m) => ({ default: m.LoginGate })),
)
const ThemeSelector = lazy(() =>
  import('@/components/ui/ThemeSelector').then((m) => ({ default: m.ThemeSelector })),
)

const FloatingActivityMonitor = lazy(() =>
  import('@/components/ui/FloatingActivityMonitor').then((m) => ({
    default: m.FloatingActivityMonitor,
  })),
)
const GlobalQuickSearch = lazy(() =>
  import('@/components/ui/GlobalQuickSearch').then((m) => ({
    default: m.GlobalQuickSearch,
  })),
)
const RightWidgetSidebar = lazy(() =>
  import('@/components/widgets/RightWidgetSidebar').then((m) => ({
    default: m.RightWidgetSidebar,
  })),
)
const LiveVoiceOverlay = lazy(() =>
  import('@/components/chat/voice/LiveVoiceOverlay').then((m) => ({
    default: m.LiveVoiceOverlay,
  })),
)

const AppearanceStudio = lazy(() =>
  import('@/components/views/AppearanceStudio').then((m) => ({ default: m.AppearanceStudio })),
)
const DashboardView = lazy(() =>
  import('@/components/views/DashboardView').then((m) => ({ default: m.DashboardView })),
)
const KnowledgeGraphView = lazy(() =>
  import('@/components/views/KnowledgeGraphView').then((m) => ({
    default: m.KnowledgeGraphView,
  })),
)
const SetupView = lazy(() =>
  import('@/components/views/SetupView').then((m) => ({ default: m.SetupView })),
)
const GatewaysView = lazy(() =>
  import('@/components/views/GatewaysView').then((m) => ({ default: m.GatewaysView })),
)
const MemoryView = lazy(() =>
  import('@/components/views/MemoryView').then((m) => ({ default: m.MemoryView })),
)
const AutomationView = lazy(() =>
  import('@/components/views/AutomationView').then((m) => ({ default: m.AutomationView })),
)

interface ToastItem {
  id: number
  message: string
  kind: 'info' | 'success' | 'error'
}

const TOAST_POSITION_STACK_CLASS: Record<
  NonNullable<UiCustomization['surface']['toast_position']>,
  string
> = {
  top_center: 'top-5 left-1/2 -translate-x-1/2 items-center',
  top_right: 'top-5 right-5 items-end',
  top_left: 'top-5 left-5 items-start',
  bottom_center: 'bottom-5 left-1/2 -translate-x-1/2 items-center',
  bottom_right: 'bottom-5 right-5 items-end',
  bottom_left: 'bottom-5 left-5 items-start',
}

const TOAST_POSITION_TO_BEUI: Record<
  NonNullable<UiCustomization['surface']['toast_position']>,
  'top-left' | 'top-center' | 'top-right' | 'bottom-left' | 'bottom-center' | 'bottom-right'
> = {
  top_left: 'top-left',
  top_center: 'top-center',
  top_right: 'top-right',
  bottom_left: 'bottom-left',
  bottom_center: 'bottom-center',
  bottom_right: 'bottom-right',
}

function ConnectedPromptComposer(
  props: Omit<ComponentProps<typeof PromptComposer>, 'value' | 'onChange'>,
) {
  const value = useComposerDraft()
  return <PromptComposer {...props} value={value} onChange={setComposerDraft} />
}

const DOCK_RIGHT_GUTTER_PX: Readonly<
  Record<UiCustomization['components']['right_menubar']['dock_style'], number>
> = {
  attached_rail: 54,
  minimal_strip: 56,
  floating_capsule: 68,
  glass_pill: 68,
  vengeance_glass_dock: 68,
  skiper98_vtooltip: 68,
}

function GpuGlideMain({
  sidebarOpen,
  sidebarVisible,
  rightWidgetsOpen,
  dockHidden,
  dockStyle,
  children,
}: {
  sidebarOpen: boolean
  sidebarVisible: boolean
  rightWidgetsOpen: boolean
  dockHidden: boolean
  dockStyle: UiCustomization['components']['right_menubar']['dock_style']
  children: React.ReactNode
}) {
  const { isOpen: previewOpen, previewConfig } = useGlobalPreview()
  const mainRef = useRef<HTMLElement>(null)
  const dockVisible =
    !dockHidden && !rightWidgetsOpen && !(previewOpen && previewConfig.autoHideDock)
  const rightSlotState = previewOpen ? 'preview' : rightWidgetsOpen ? 'widgets' : 'dock'
  const dockGutterPx = dockVisible ? (DOCK_RIGHT_GUTTER_PX[dockStyle] ?? 68) : 0
  useGpuHorizontalGlide(
    mainRef,
    `${sidebarVisible ? 1 : 0}:${sidebarOpen ? 1 : 0}:${rightSlotState}`,
  )
  return (
    <main
      ref={mainRef}
      data-right-dock={dockVisible ? 'visible' : 'hidden'}
      style={dockGutterPx > 0 ? { paddingRight: `${dockGutterPx}px` } : undefined}
      className="zenko-main-stage relative flex min-w-0 flex-1 flex-col overflow-hidden"
    >
      {children}
    </main>
  )
}

/**
 * Pure deterministic active-model resolver (zero hardcoded model/provider IDs).
 * Rejects stale cross-provider `session.model_override` values (e.g. a local launcher model or
 * foreign provider slug left over after switching to another provider) so the Chatbox UI and
 * outgoing turns always stay in sync with the active provider & `lead_model`.
 */
function resolveEffectiveActiveModel(
  sessionOverride: string | null | undefined,
  leadModel: string | undefined,
  providerModels: readonly ModelInfo[],
  modelsMatchActiveProvider: boolean,
  activeProviderId: string,
  activeProviderIsLocalOrCustom: boolean,
  localRuntimes: readonly { id?: string; provider?: string; model_id?: string }[],
): string {
  const cleanOverride = sessionOverride?.trim() || ''
  const cleanLead = leadModel?.trim() || ''
  if (cleanOverride) {
    const lowerOverride = cleanOverride.toLowerCase()
    const lowerProvider = activeProviderId.toLowerCase()
    if (cleanLead && lowerOverride === cleanLead.toLowerCase()) {
      return cleanLead
    }
    const belongsToActiveLocal = localRuntimes.some(
      (rt) =>
        (rt.provider || '').toLowerCase() === lowerProvider &&
        ((rt.id || '').toLowerCase() === lowerOverride ||
          (rt.model_id || '').toLowerCase() === lowerOverride),
    )
    const belongsToForeignLocal =
      !belongsToActiveLocal &&
      localRuntimes.some(
        (rt) =>
          (rt.provider || '').toLowerCase() !== lowerProvider &&
          ((rt.id || '').toLowerCase() === lowerOverride ||
            (rt.model_id || '').toLowerCase() === lowerOverride),
      )
    const looksLikeLocalArtifactOnCloud =
      !activeProviderIsLocalOrCustom &&
      (lowerOverride.endsWith('.gguf') ||
        lowerOverride.endsWith('.ggml') ||
        lowerOverride.startsWith('~/') ||
        lowerOverride.startsWith('/'))
    const inActiveCatalog =
      !modelsMatchActiveProvider ||
      providerModels.length === 0 ||
      activeProviderIsLocalOrCustom ||
      providerModels.some((m) => m.id.toLowerCase() === lowerOverride)
    if (!belongsToForeignLocal && !looksLikeLocalArtifactOnCloud && inActiveCatalog) {
      return cleanOverride
    }
  }
  if (cleanLead) return cleanLead
  if (modelsMatchActiveProvider && providerModels[0]?.id) return providerModels[0].id
  return cleanOverride || ''
}

export default function App() {
  const initialBootCache = useMemo(() => {
    const cached = readBootCache()
    if (cached?.ui) {
      const normalized = normalizeUiCustomization(cached.ui)
      applyUiCustomization(normalized)
      return { ...cached, ui: normalized }
    }
    return null
  }, [])
  const [authorized, setAuthorized] = useState(true)
  const [loaded, setLoaded] = useState(() => Boolean(initialBootCache?.ui))
  const [activeView, setActiveView] = useState<ActiveView>('chat')
  const [sidebarOpen, setSidebarOpen] = useState(true)
  const [rightWidgetsOpen, setRightWidgetsOpen] = useState(false)
  const [rightWidgetsMounted, setRightWidgetsMounted] = useState(false)
  const [monitorOpen, setMonitorOpen] = useState(false)
  const [terminalBuffers, setTerminalBuffers] = useState<Record<string, string>>({})
  const [quickCustomizerOpen, setQuickCustomizerOpen] = useState(false)
  const [cmdKOpen, setCmdKOpen] = useState(false)
  const [clearConfirmOpen, setClearConfirmOpen] = useState(false)
  const [settingsJumpPageId, setSettingsJumpPageId] = useState<string | null>(null)
  const [studioJumpTarget, setStudioJumpTarget] = useState<{
    categoryId: string
    subId: string
  } | null>(null)

  const [config, setConfig] = useState<any>(() => initialBootCache?.config ?? null)
  const [telemetry, setTelemetry] = useState<DaemonTelemetry | undefined>()
  const [sessions, setSessions] = useState<Session[]>(() => initialBootCache?.sessions ?? [])
  const [projects, setProjects] = useState<ChatProject[]>(() => initialBootCache?.projects ?? [])
  const [projectIcons, setProjectIcons] = useState<StudioOption[]>([])
  const [activeSessionId, setActiveSessionId] = useState<string | null>(null)
  const [isTemporaryChat, setIsTemporaryChat] = useState(false)
  const [temporarySession, setTemporarySession] = useState<Session | null>(null)
  const [events, setEvents] = useState<SessionEvent[]>([])
  const [siblings, setSiblings] = useState<Record<string, string[]>>({})
  const [pendingApprovals, setPendingApprovals] = useState<ApprovalRecord[]>([])
  const [pendingClarifications, setPendingClarifications] = useState<ClarificationRecord[]>([])
  const [liveOrchestrator, setLiveOrchestrator] = useState<OrchestratorStatus | null>(null)
  const [models, setModels] = useState<ModelInfo[]>([])
  const [modelsProvider, setModelsProvider] = useState<string>('')
  const [liveContextBySession, setLiveContextBySession] = useState<
    Record<string, { used: number; rev: number }>
  >({})
  const [logs, setLogs] = useState<LogEntry[]>([])
  const [jobs, setJobs] = useState<BackgroundJob[]>([])
  const [subagents, setSubagents] = useState<SubagentRecord[]>([])
  const [subagentRoles, setSubagentRoles] = useState<SubagentRoleDescriptor[]>([])
  const [queuedPrompts, setQueuedPrompts] = useState<QueuedPrompt[]>([])
  const [sessionTasks, setSessionTasks] = useState<SessionTask[]>([])
  const [sessionCheckpoints, setSessionCheckpoints] = useState<WorkspaceCheckpoint[]>([])
  const [skillVersion, setSkillVersion] = useState(0)
  const [logCategories, setLogCategories] = useState<LogCategoryMeta[]>([])
  const [logCounts, setLogCounts] = useState<Record<string, number>>({})
  const [logsDir, setLogsDir] = useState<string>('')
  const [taskKinds, setTaskKinds] = useState<TaskKindMeta[]>([])
  const [hubDir, setHubDir] = useState<string>('')
  const [hubCategories, setHubCategories] = useState<HubCategoryMeta[]>([])

  const [ui, setUi] = useState<UiCustomization | null>(() => initialBootCache?.ui ?? null)
  const [presets, setPresets] = useState<ThemePresetMeta[]>([])
  const [chatUiPresets, setChatUiPresets] = useState<ChatUiStylePreset[]>([])
  const [uiProfiles, setUiProfiles] = useState<UiProfile[]>([])
  const [globalThemeSchema, setGlobalThemeSchema] = useState<StudioSubComponent[]>([])
  const [studioSchema, setStudioSchema] = useState<StudioCategory[]>([])
  const [settingsSchema, setSettingsSchema] = useState<SettingsGroupSchema[]>([])
  const [executionPolicyOptions, setExecutionPolicyOptions] = useState<StudioOption[]>([])
  const [browserEngineOptions, setBrowserEngineOptions] = useState<StudioOption[]>([])
  const [browserLaunchModeOptions, setBrowserLaunchModeOptions] = useState<StudioOption[]>([])
  const [providers, setProviders] = useState<ProviderDescriptor[]>([])
  const [cliAgents, setCliAgents] = useState<CliAgentStatus[]>([])
  const [openaiCodexOAuth, setOpenaiCodexOAuth] = useState<OpenAiOAuthStatus | null>(null)
  const [conciseModes, setConciseModes] = useState<ConciseModeDescriptor[]>([])
  const [zmodes, setZModes] = useState<ZModeDescriptor[]>([])
  const [thinkingLevels, setThinkingLevels] = useState<ThinkingLevelDescriptor[]>([])
  const [zmodeCustomized, setZModeCustomized] = useState(false)
  const [configuredProviders, setConfiguredProviders] = useState<Record<string, boolean>>({})
  const [providerKeyPreviews, setProviderKeyPreviews] = useState<Record<string, string>>({})
  const [hasProviderKey, setHasProviderKey] = useState(false)
  const [hasTelegram, setHasTelegram] = useState(false)
  const [hasBraveSearchKey, setHasBraveSearchKey] = useState(false)
  const [hasTavilySearchKey, setHasTavilySearchKey] = useState(false)
  const [webSearchProviders, setWebSearchProviders] = useState<WebSearchProviderDescriptor[]>([])
  const [mcpServers, setMcpServers] = useState<McpServerStatus[]>([])
  const [lspRegistry, setLspRegistry] = useState<LspServerDescriptor[]>([])
  const [lspActive, setLspActive] = useState<LspServerRuntimeStatus[]>([])

  // Live streaming state (composer draft lives in isolated external store to avoid App re-renders on typing)
  const [composerAttachments, setComposerAttachments] = useState<ComposerAttachmentItem[]>([])
  const [draftPolicy, setDraftPolicy] = useState<PermissionMode | null>(null)
  const [branchParent, setBranchParent] = useState<string | null | undefined>(undefined)
  const [liveThinking, setLiveThinking] = useState('')
  const [liveText, setLiveText] = useState('')
  const [liveTools, setLiveTools] = useState<LiveToolItem[]>([])
  const [liveTimeline, setLiveTimeline] = useState<ExecutionTimelineEntry[]>([])
  const [isRunning, setIsRunning] = useState(false)
  const [turnStartedAt, setTurnStartedAt] = useState<number | null>(null)
  const [liveTurnError, setLiveTurnError] = useState<{
    title: string
    detail: string
    retrying: boolean
  } | null>(null)
  const [stoppedRun, setStoppedRun] = useState<{
    words: string[]
    reason: string
  } | null>(null)
  const [toasts, setToasts] = useState<ToastItem[]>([])
  const [liveVoiceOpen, setLiveVoiceOpen] = useState(false)
  const [personaGreeting, setPersonaGreeting] = useState<PersonaGreetingSnapshot | null>(null)
  const [isSessionLoading, setIsSessionLoading] = useState(false)

  const activeSidRef = useRef<string | null>(null)
  activeSidRef.current = activeSessionId
  const loadedSidRef = useRef<string | null>(null)
  const resetSseBuffersRef = useRef<(() => void) | null>(null)
  const chatStageRef = useRef<HTMLDivElement | null>(null)
  const composerDockObserverRef = useRef<ResizeObserver | null>(null)

  const attachComposerDockRef = useCallback((el: HTMLDivElement | null) => {
    composerDockObserverRef.current?.disconnect()
    composerDockObserverRef.current = null
    if (!el) {
      chatStageRef.current?.style.removeProperty('--zenko-composer-dock-h')
      return
    }
    const syncDockHeight = () => {
      const h = Math.ceil(el.getBoundingClientRect().height)
      if (h > 0 && chatStageRef.current) {
        chatStageRef.current.style.setProperty('--zenko-composer-dock-h', `${h}px`)
      }
    }
    syncDockHeight()
    if (typeof ResizeObserver !== 'undefined') {
      const ro = new ResizeObserver(syncDockHeight)
      ro.observe(el)
      composerDockObserverRef.current = ro
    }
  }, [])
  const prevSessionBeforeTempRef = useRef<string | null>(null)
  const uiRef = useRef<UiCustomization | null>(null)
  uiRef.current = ui
  const notificationsRef = useRef<ToastNotificationsConfig>(DEFAULT_TOAST_NOTIFICATIONS)
  notificationsRef.current = {
    ...DEFAULT_TOAST_NOTIFICATIONS,
    ...(config?.notifications || {}),
  }
  const loadSessionSeqRef = useRef<number>(0)
  const loadSessionAbortRef = useRef<AbortController | null>(null)
  const isRunningRef = useRef<boolean>(false)
  isRunningRef.current = isRunning
  const lastPromptRef = useRef<string>('')
  const liveTextRef = useRef<string>('')
  liveTextRef.current = liveText
  const saveUiTimer = useRef<number | undefined>(undefined)

  useEffect(() => {
    trackThemeTransitionPointer()
    return () => {
      window.clearTimeout(saveUiTimer.current)
      composerDockObserverRef.current?.disconnect()
    }
  }, [])

  const toast = useCallback(
    (
      message: string,
      kind: 'info' | 'success' | 'error' = 'info',
      category?: Exclude<keyof ToastNotificationsConfig, 'enabled'>,
    ) => {
      const prefs = notificationsRef.current
      if (!prefs.enabled) return
      const resolvedCategory = category ?? (kind === 'error' ? 'errors' : 'system_actions')
      if (!prefs[resolvedCategory]) return
      if (uiRef.current?.surface.toast_style === 'easeui_toast') {
        if (kind === 'success') easeToast.success(message)
        else if (kind === 'error') easeToast.error(message)
        else easeToast(message)
        return
      }
      const id = Date.now() + Math.random()
      setToasts((prev) => [...prev.slice(-3), { id, message, kind }])
      setTimeout(() => setToasts((prev) => prev.filter((t) => t.id !== id)), 3400)
    },
    [],
  )

  const loadSession = useCallback(
    async (sid: string, opts?: { preserveLive?: boolean; silent?: boolean }) => {
      const seq = ++loadSessionSeqRef.current
      loadSessionAbortRef.current?.abort()
      const controller = new AbortController()
      loadSessionAbortRef.current = controller
      const switching = !opts?.preserveLive && !opts?.silent && loadedSidRef.current !== sid
      if (switching) {
        setIsSessionLoading(true)
      }
      try {
        const data = await api<{
          session: Session
          events: SessionEvent[]
          siblings: Record<string, string[]>
          pending_approvals: ApprovalRecord[]
          pending_clarifications?: ClarificationRecord[]
          queued_prompts?: QueuedPrompt[]
          tasks?: SessionTask[]
          checkpoints?: WorkspaceCheckpoint[]
        }>(`/api/sessions/${encodeURIComponent(sid)}`, { signal: controller.signal })
        setCachedSession(sid, data)
        if (seq !== loadSessionSeqRef.current || activeSidRef.current !== sid) {
          return
        }
        loadedSidRef.current = sid
        const running =
          data.session.status === 'running' || data.session.status === 'waiting_approval'
        setEvents(data.events)
        setSiblings(data.siblings)
        setPendingApprovals(data.pending_approvals)
        setPendingClarifications(data.pending_clarifications || [])
        setQueuedPrompts(data.queued_prompts || [])
        setSessionTasks(data.tasks || [])
        setSessionCheckpoints(data.checkpoints || [])
        isRunningRef.current = running
        setIsRunning(running)
        if (!running) {
          setTurnStartedAt(null)
        }
        if (!opts?.preserveLive || !running) {
          setLiveThinking('')
          setLiveText('')
          setLiveTools([])
          setLiveTimeline([])
        }
        if (data.session.channel === 'ephemeral') {
          setTemporarySession(data.session)
          setIsTemporaryChat(true)
        } else {
          setSessions((prev) =>
            prev.some((s) => s.id === sid)
              ? prev.map((s) => (s.id === sid ? data.session : s))
              : [...prev, data.session],
          )
        }
      } catch (err: any) {
        if (err?.name === 'AbortError') return
        /* session might have been deleted */
      } finally {
        if (seq === loadSessionSeqRef.current) {
          setIsSessionLoading(false)
        }
      }
    },
    [],
  )

  const ensureStudioSchemas = useCallback(async () => {
    const schemas = await loadStudioSchemas()
    if (!schemas) return
    if (schemas.presets?.length) setPresets(schemas.presets)
    if (schemas.chat_ui_presets?.length) setChatUiPresets(schemas.chat_ui_presets)
    if (schemas.global_theme_schema?.length) setGlobalThemeSchema(schemas.global_theme_schema)
    if (schemas.studio_schema?.length) setStudioSchema(schemas.studio_schema)
  }, [])

  const ensureSettingsSchemas = useCallback(async (force = false) => {
    const schemas = await loadSettingsSchemas(force)
    if (!schemas) return
    if (schemas.settings_schema?.length) setSettingsSchema(schemas.settings_schema)
    if (schemas.execution_policy_options?.length) {
      setExecutionPolicyOptions(schemas.execution_policy_options)
    }
    if (schemas.browser_engine_options?.length) {
      setBrowserEngineOptions(schemas.browser_engine_options)
    }
    if (schemas.browser_launch_mode_options?.length) {
      setBrowserLaunchModeOptions(schemas.browser_launch_mode_options)
    }
    if (schemas.cli_agents?.length) setCliAgents(schemas.cli_agents)
  }, [])

  const bootstrap = useCallback(async () => {
    try {
      const data = await api<BootstrapResponse>('/api/bootstrap?lite=1')
      let normalizedUi: UiCustomization | null = null
      if (data.active_profile?.config) {
        normalizedUi = normalizeUiCustomization(data.active_profile.config)
        setUi(normalizedUi)
        applyUiCustomization(normalizedUi)
      }
      setPresets(data.presets || [])
      setChatUiPresets(data.chat_ui_presets || [])
      setUiProfiles(data.profiles || [])
      if (data.global_theme_schema?.length) setGlobalThemeSchema(data.global_theme_schema)
      if (data.studio_schema?.length) setStudioSchema(data.studio_schema)
      if (data.settings_schema?.length) setSettingsSchema(data.settings_schema)
      setExecutionPolicyOptions(data.execution_policy_options || [])
      setBrowserEngineOptions(data.browser_engine_options || [])
      setBrowserLaunchModeOptions(data.browser_launch_mode_options || [])
      if (!data.authorized) {
        setAuthorized(false)
        setLoaded(true)
        return
      }
      setAuthorized(true)
      setConfig(data.config)
      setTelemetry(data.telemetry)
      setSessions(data.sessions || [])
      setProjects(data.projects || [])
      setProjectIcons(data.project_icons || [])
      setProviders(data.providers || [])
      setCliAgents(data.cli_agents || [])
      setOpenaiCodexOAuth(data.openai_codex_oauth || null)
      setConciseModes(data.concise_modes || [])
      setZModes(data.zmodes || [])
      setThinkingLevels(data.thinking_levels || [])
      setZModeCustomized(Boolean(data.zmode_customized))
      setConfiguredProviders(data.configured_providers || {})
      setProviderKeyPreviews(data.provider_key_previews || {})
      setPendingApprovals(data.pending_approvals || [])
      setPendingClarifications(data.pending_clarifications || [])
      setHasProviderKey(Boolean(data.has_provider_key ?? data.has_openrouter_key))
      setHasTelegram(Boolean(data.has_telegram_token))
      setHasBraveSearchKey(Boolean(data.has_brave_search_key))
      setHasTavilySearchKey(Boolean(data.has_tavily_search_key))
      setWebSearchProviders(data.web_search_providers || [])
      setMcpServers(data.mcp_servers || [])
      setLspRegistry(data.lsp_registry || [])
      setLspActive(data.lsp_active || [])
      setLogCategories(data.log_categories || [])
      setLogCounts(data.log_counts || {})
      setLogsDir(data.logs_dir || '')
      setTaskKinds(data.task_kinds || [])
      setHubDir(data.hub_dir || '')
      setHubCategories(data.hub_categories || [])
      setJobs(data.jobs || [])
      setSubagents(data.subagents || [])
      setSubagentRoles(data.subagent_roles || [])

      if (normalizedUi) {
        writeBootCache({
          ui: normalizedUi,
          sessions: data.sessions || [],
          projects: data.projects || [],
          config: data.config,
        })
      }

      // Open WebUI cleanly on a fresh New Session canvas unless a session is already active
      const existingSid = activeSidRef.current
      if (existingSid && data.sessions?.some((s) => s.id === existingSid)) {
        setActiveSessionId(existingSid)
        await loadSession(existingSid)
      } else {
        setActiveSessionId(null)
        setEvents([])
        setSessionTasks([])
        setSessionCheckpoints([])
        setQueuedPrompts([])
        setIsRunning(false)
      }
      const bootProvider = data.config?.provider?.kind || ''
      api<ModelInfo[]>(
        bootProvider ? `/api/models?provider=${encodeURIComponent(bootProvider)}` : '/api/models',
      )
        .then((list) => {
          setModels(list)
          setModelsProvider(bootProvider)
        })
        .catch(() => {})
      api<LogEntry[]>('/api/logs').then(setLogs).catch(() => {})
      setLoaded(true)
    } catch (e: any) {
      toast(e.message, 'error')
      setLoaded(true)
    }
  }, [loadSession, toast])

  useEffect(() => {
    bootstrap()
  }, [bootstrap])

  // Idle predictive warming of secondary views & static schemas
  useEffect(() => {
    if (!authorized || !loaded) return
    return scheduleIdlePrefetch()
  }, [authorized, loaded])

  // Lazy-load heavy Studio & Settings schemas on demand when opening those panels or Command Palette
  useEffect(() => {
    if (!authorized) return
    if (
      (activeView === 'appearance' || quickCustomizerOpen || cmdKOpen) &&
      studioSchema.length === 0
    ) {
      void ensureStudioSchemas()
    }
    if ((activeView === 'setup' || cmdKOpen) && settingsSchema.length === 0) {
      void ensureSettingsSchemas()
    }
  }, [
    authorized,
    activeView,
    quickCustomizerOpen,
    cmdKOpen,
    studioSchema.length,
    settingsSchema.length,
    ensureStudioSchemas,
    ensureSettingsSchemas,
  ])

  // Keyboard shortcuts: Cmd/Ctrl+K (Command Palette), Cmd/Ctrl+. (Quick Customizer), & Ctrl+=/Ctrl+-/Ctrl+0 (App Zoom)
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'k') {
        e.preventDefault()
        setCmdKOpen((o) => !o)
      } else if ((e.metaKey || e.ctrlKey) && e.key === '.') {
        e.preventDefault()
        setQuickCustomizerOpen((o) => !o)
      } else if ((e.metaKey || e.ctrlKey) && (e.key === '=' || e.key === '+')) {
        e.preventDefault()
        setUi((prev) => {
          if (!prev) return prev
          const nextZoom = clampAppZoom((prev.layout?.app_zoom_percent ?? 100) + APP_ZOOM_STEP)
          const next = normalizeUiCustomization({
            ...prev,
            layout: { ...prev.layout, app_zoom_percent: nextZoom },
          })
          applyUiCustomization(next)
          void api('/api/ui/customization', { method: 'PATCH', body: JSON.stringify(next) }).catch(() => {})
          toast(`App Zoom · ${nextZoom}%`, 'info')
          return next
        })
      } else if ((e.metaKey || e.ctrlKey) && (e.key === '-' || e.key === '_')) {
        e.preventDefault()
        setUi((prev) => {
          if (!prev) return prev
          const nextZoom = clampAppZoom((prev.layout?.app_zoom_percent ?? 100) - APP_ZOOM_STEP)
          const next = normalizeUiCustomization({
            ...prev,
            layout: { ...prev.layout, app_zoom_percent: nextZoom },
          })
          applyUiCustomization(next)
          void api('/api/ui/customization', { method: 'PATCH', body: JSON.stringify(next) }).catch(() => {})
          toast(`App Zoom · ${nextZoom}%`, 'info')
          return next
        })
      } else if ((e.metaKey || e.ctrlKey) && e.key === '0') {
        e.preventDefault()
        setUi((prev) => {
          if (!prev) return prev
          const next = normalizeUiCustomization({
            ...prev,
            layout: { ...prev.layout, app_zoom_percent: 100 },
          })
          applyUiCustomization(next)
          void api('/api/ui/customization', { method: 'PATCH', body: JSON.stringify(next) }).catch(() => {})
          toast('App Zoom · 100%', 'info')
          return next
        })
      } else if (e.altKey && e.shiftKey && !e.ctrlKey && !e.metaKey && e.key.toLowerCase() === 'v') {
        e.preventDefault()
        setLiveVoiceOpen((o) => !o)
      } else if (e.key === 'Escape') {
        setCmdKOpen(false)
        setQuickCustomizerOpen(false)
      }
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [toast])

  // Live Daemon SSE Subscription with rAF-coalesced streaming buffers (max 1 React commit/frame)
  useEffect(() => {
    if (!authorized || !loaded) return

    let pendingThinking = ''
    let pendingText = ''
    let streamOwnerSid: string | null = null
    let hasLiveThinkingInTurn = false
    let needsThinkingSep = false
    let pendingJobChunks: Record<string, { chunk: string; bytes?: number }> = {}
    let pendingLogs: LogEntry[] = []
    let flushRafId: number | null = null

    const flushStreamBuffers = () => {
      flushRafId = null
      if (streamOwnerSid !== null && activeSidRef.current !== streamOwnerSid) {
        pendingThinking = ''
        pendingText = ''
        hasLiveThinkingInTurn = false
        needsThinkingSep = false
        streamOwnerSid = null
      }
      if (pendingThinking) {
        const delta = pendingThinking
        pendingThinking = ''
        const sep = needsThinkingSep && hasLiveThinkingInTurn && !delta.startsWith('\n') ? '\n\n' : ''
        needsThinkingSep = false
        hasLiveThinkingInTurn = true
        const bufferedNote = liveTextRef.current.trim()
        if (bufferedNote) {
          liveTextRef.current = ''
          setLiveText('')
        }
        setLiveThinking((t) => (t ? `${t}${sep}${delta}` : delta))
        setLiveTimeline((prev) => {
          const next = [...prev]
          if (bufferedNote) {
            next.push({
              id: `live-note-${Date.now()}-${next.length}`,
              kind: 'note',
              text: bufferedNote,
            })
          }
          const last = next[next.length - 1]
          if (last && last.kind === 'thinking') {
            next[next.length - 1] = { ...last, text: last.text + delta, active: true }
          } else {
            next.push({
              id: `live-think-${Date.now()}-${next.length}`,
              kind: 'thinking',
              text: delta,
              active: true,
            })
          }
          return next
        })
      }
      if (pendingText) {
        const delta = pendingText
        pendingText = ''
        setLiveText((t) => t + delta)
        setLiveTimeline((prev) => {
          const last = prev[prev.length - 1]
          if (!last || last.kind !== 'thinking' || !last.active) return prev
          const next = [...prev]
          next[next.length - 1] = { ...last, active: false }
          return next
        })
      }
      const jobKeys = Object.keys(pendingJobChunks)
      if (jobKeys.length > 0) {
        const batch = pendingJobChunks
        pendingJobChunks = {}
        setTerminalBuffers((prev) => {
          const next = { ...prev }
          for (const jid of jobKeys) {
            next[jid] = appendBoundedTerminal(next[jid] || '', batch[jid].chunk)
          }
          return next
        })
        const bytesUpdates = jobKeys.filter((jid) => typeof batch[jid].bytes === 'number')
        if (bytesUpdates.length > 0) {
          setJobs((prev) =>
            prev.map((j) =>
              batch[j.id] && typeof batch[j.id].bytes === 'number'
                ? { ...j, bytes_written: batch[j.id].bytes! }
                : j,
            ),
          )
        }
      }
      if (pendingLogs.length > 0) {
        const batch = pendingLogs
        pendingLogs = []
        setLogs((prev) => [...prev.slice(-(240 - Math.min(batch.length, 240))), ...batch])
        setLogCounts((prev) => {
          const next = { ...prev }
          for (const entry of batch) {
            const cat = entry.category || 'system'
            next[cat] = (next[cat] || 0) + 1
          }
          return next
        })
      }
    }

    const scheduleFlush = () => {
      if (flushRafId === null) {
        flushRafId = window.requestAnimationFrame(flushStreamBuffers)
      }
    }

    const discardLiveTextBuffers = () => {
      pendingThinking = ''
      pendingText = ''
      streamOwnerSid = null
      hasLiveThinkingInTurn = false
      needsThinkingSep = false
    }

    const inFlightToolMeta = new Map<string, { name: string; args_preview?: string }>()
    resetSseBuffersRef.current = () => {
      if (flushRafId !== null) {
        window.cancelAnimationFrame(flushRafId)
        flushRafId = null
      }
      discardLiveTextBuffers()
      inFlightToolMeta.clear()
    }
    const completedTaskIds = new Set<string>()
    const recentToastKeys = new Map<string, number>()
    let lastTaskCompletedToastAt = 0
    const emitDedupedToast = (
      key: string,
      msg: string,
      tone: 'info' | 'success' | 'error',
      category: Exclude<keyof ToastNotificationsConfig, 'enabled'>,
    ) => {
      const now = Date.now()
      const prev = recentToastKeys.get(key)
      if (prev && now - prev < 2500) return
      recentToastKeys.set(key, now)
      if (recentToastKeys.size > 60) {
        for (const [k, ts] of recentToastKeys) {
          if (now - ts > 10_000) recentToastKeys.delete(k)
        }
      }
      toast(msg, tone, category)
    }

    const handlers: Record<string, (ev: any, sid: string | null) => void> = {
      session_updated: (ev, sid) => {
        setSessions((prev) =>
          prev.map((s) =>
            s.id === ev.session_id
              ? { ...s, status: ev.status, title: ev.title ?? s.title }
              : s,
          ),
        )
        if (sid && ev.session_id === sid) {
          const running = ev.status === 'running' || ev.status === 'waiting_approval'
          const wasRunning = isRunningRef.current
          if (running) {
            isRunningRef.current = true
            setIsRunning(true)
            setTurnStartedAt((prev) => prev ?? Date.now())
          } else {
            // Flush any queued rAF text/thinking deltas so nothing blanks during the fetch,
            // and let loadSession(sid) atomically commit final events + setIsRunning(false)
            // + live buffer clear in a single batched React render (zero close-eye blink).
            if (flushRafId !== null) {
              window.cancelAnimationFrame(flushRafId)
              flushRafId = null
            }
            flushStreamBuffers()
            discardLiveTextBuffers()
            isRunningRef.current = false
            void loadSession(sid)
            if (wasRunning && ev.status === 'idle' && Date.now() - lastTaskCompletedToastAt > 3000) {
              emitDedupedToast(`turn_done:${sid}`, 'Agent turn completed', 'success', 'turn_completed')
            }
          }
        }
      },
      user_message_accepted: (ev, sid) => {
        if (ev.session_id) {
          setLiveContextBySession((prev) => {
            const cur = prev[ev.session_id]
            return { ...prev, [ev.session_id]: { used: cur?.used ?? 0, rev: (cur?.rev ?? 0) + 1 } }
          })
        }
        if (!sid || ev.session_id !== sid) return
        setTurnStartedAt((prev) => prev ?? Date.now())
        loadSession(sid, { preserveLive: true })
      },
      thinking_delta: (ev, sid) => {
        if (sid && ev.session_id === sid && typeof ev.text === 'string') {
          if (streamOwnerSid && streamOwnerSid !== sid) discardLiveTextBuffers()
          streamOwnerSid = sid
          pendingThinking += ev.text
          scheduleFlush()
        }
      },
      text_delta: (ev, sid) => {
        if (sid && ev.session_id === sid && typeof ev.text === 'string') {
          if (streamOwnerSid && streamOwnerSid !== sid) discardLiveTextBuffers()
          streamOwnerSid = sid
          pendingText += ev.text
          scheduleFlush()
        }
      },
      tool_call_started: (ev, sid) => {
        if (!sid || ev.session_id !== sid) return
        if (ev.call_id && ev.tool_name) {
          inFlightToolMeta.set(String(ev.call_id), {
            name: String(ev.tool_name),
            args_preview: typeof ev.args_preview === 'string' ? ev.args_preview : undefined,
          })
        }
        flushStreamBuffers()
        if (hasLiveThinkingInTurn) {
          needsThinkingSep = true
        }
        const bufferedNote = liveTextRef.current.trim()
        if (bufferedNote) {
          liveTextRef.current = ''
          setLiveText('')
        }
        const startedTool = {
          id: ev.call_id,
          name: ev.tool_name,
          args_preview: ev.args_preview,
          status: 'running' as const,
          content: '',
        }
        setLiveTools((prev) => [
          ...prev,
          {
            call_id: ev.call_id,
            tool_name: ev.tool_name,
            args_preview: ev.args_preview,
            status: 'running',
          },
        ])
        setLiveTimeline((prev) => {
          const next = prev.map((entry) =>
            entry.kind === 'thinking' && entry.active ? { ...entry, active: false } : entry,
          )
          if (bufferedNote) {
            next.push({
              id: `live-note-${Date.now()}-${next.length}`,
              kind: 'note',
              text: bufferedNote,
            })
          }
          const last = next[next.length - 1]
          if (last && last.kind === 'tools') {
            next[next.length - 1] = { ...last, tools: [...last.tools, startedTool] }
          } else {
            next.push({
              id: `live-tools-${ev.call_id}`,
              kind: 'tools',
              tools: [startedTool],
            })
          }
          return next
        })
      },
      tool_call_finished: (ev, sid) => {
        if (ev.session_id) {
          setLiveContextBySession((prev) => {
            const cur = prev[ev.session_id]
            return { ...prev, [ev.session_id]: { used: cur?.used ?? 0, rev: (cur?.rev ?? 0) + 1 } }
          })
        }
        if (!sid || ev.session_id !== sid) return
        const toolMeta = ev.call_id ? inFlightToolMeta.get(String(ev.call_id)) : undefined
        if (ev.call_id) inFlightToolMeta.delete(String(ev.call_id))
        if (toolMeta) {
          if (toolMeta.name === 'widget_tool' && !ev.is_error) {
            window.dispatchEvent(new CustomEvent('zenko-widgets-updated'))
            if (
              typeof ev.output_preview === 'string' &&
              ev.output_preview.includes('"open_right_sidebar"') &&
              ev.output_preview.includes('true')
            ) {
              setRightWidgetsMounted(true)
              setRightWidgetsOpen(true)
            }
          }
          const activityToast = describeToolActivityToast({
            name: toolMeta.name,
            args_preview: toolMeta.args_preview,
            content: typeof ev.output_preview === 'string' ? ev.output_preview : undefined,
            is_error: Boolean(ev.is_error),
          })
          if (activityToast) {
            emitDedupedToast(
              `tool:${activityToast.message}`,
              activityToast.message,
              activityToast.tone,
              activityToast.category,
            )
          }
        }
        setLiveTools((prev) =>
          prev.map((t) =>
            t.call_id === ev.call_id
              ? {
                  ...t,
                  status: ev.is_error ? 'error' : 'ok',
                  duration_ms: ev.duration_ms,
                  diff: ev.diff,
                  output_preview: ev.output_preview,
                }
              : t,
          ),
        )
        setLiveTimeline((prev) =>
          prev.map((entry) =>
            entry.kind === 'tools'
              ? {
                  ...entry,
                  tools: entry.tools.map((t) =>
                    t.id === ev.call_id
                      ? {
                          ...t,
                          status: ev.is_error ? 'error' : 'ok',
                          duration_ms: ev.duration_ms,
                          diff: ev.diff,
                          content: ev.output_preview || '',
                        }
                      : t,
                  ),
                }
              : entry,
          ),
        )
      },
      tool_approval_requested: (ev, sid) => {
        toast(`Approval needed: ${ev.approval.tool_name}`, 'info', 'approvals')
        if (sid && ev.approval.session_id === sid) {
          setPendingApprovals((prev) =>
            prev.some((a) => a.id === ev.approval.id) ? prev : [...prev, ev.approval],
          )
        }
      },
      tool_approval_resolved: (ev) => {
        setPendingApprovals((prev) => prev.filter((a) => a.id !== ev.approval_id))
      },
      turn_completed: (ev, sid) => {
        if (ev.session_id) {
          const promptTok = Number(ev.usage?.prompt_tokens) || 0
          const completionTok = Number(ev.usage?.completion_tokens) || 0
          const activeFill = promptTok > 0 ? promptTok + completionTok : 0
          setLiveContextBySession((prev) => {
            const cur = prev[ev.session_id]
            return {
              ...prev,
              [ev.session_id]: {
                used: activeFill > 0 ? activeFill : (cur?.used ?? 0),
                rev: (cur?.rev ?? 0) + 1,
              },
            }
          })
        }
        if (!sid || ev.session_id !== sid) return
        setLiveTurnError(null)
        api<DaemonTelemetry>('/api/telemetry').then(setTelemetry).catch(() => {})
        // Backend emits turn_completed after every intermediate LLM iteration AND right before
        // session_updated(idle). Reloading mid-run wipes liveTimeline/liveText and causes a
        // full unmount/remount blink; session_updated(idle) handles the atomic final commit.
        if (!isRunningRef.current) {
          discardLiveTextBuffers()
          void loadSession(sid)
        }
      },
      turn_error: (ev, sid) => {
        if (!sid || ev.session_id !== sid) return
        flushStreamBuffers()
        isRunningRef.current = false
        setIsRunning(false)
        setLiveTurnError({
          title: 'Agent turn interrupted',
          detail: String(ev.message || 'An unexpected error occurred during generation.'),
          retrying: false,
        })
        toast(ev.message, 'error', 'errors')
      },
      gateway_paired: (ev) => {
        toast(`Telegram paired: @${ev.peer.username || ev.peer.peer_id}`, 'success')
      },
      job_updated: (ev) => {
        if (!ev.job) return
        const updated: BackgroundJob = ev.job
        setJobs((prev) => {
          const exists = prev.some((j) => j.id === updated.id)
          return exists
            ? prev.map((j) => (j.id === updated.id ? updated : j))
            : [updated, ...prev].slice(0, 40)
        })
      },
      job_output_delta: (ev) => {
        if (!ev.job_id || typeof ev.chunk !== 'string') return
        const cur = pendingJobChunks[ev.job_id]
        pendingJobChunks[ev.job_id] = {
          chunk: cur ? cur.chunk + ev.chunk : ev.chunk,
          bytes: typeof ev.bytes_written === 'number' ? ev.bytes_written : cur?.bytes,
        }
        scheduleFlush()
      },
      steering_accepted: (ev) => {
        toast(`Steered active turn: ${ev.preview}`, 'info')
      },
      queue_updated: (ev, sid) => {
        if (!sid || ev.session_id !== sid) return
        api<QueuedPrompt[]>(`/api/sessions/${encodeURIComponent(sid)}/queue`)
          .then(setQueuedPrompts)
          .catch(() => {})
      },
      orchestrator_updated: (ev, sid) => {
        if (!sid || ev.session_id !== sid) return
        setLiveOrchestrator({
          tier: ev.tier || 'standard',
          stage: ev.stage || 'triaged',
          detail: ev.detail || '',
          model: ev.model || null,
        })
        if (ev.stage === 'compaction') {
          const raw = String(ev.detail || '')
          // Deterministic parser for: "Compacted 14 events (18200 -> 10000 tok, model=...)"
          let eventsCount = 0
          let beforeTok = 0
          let afterTok = 0
          const words = raw.split(/\s+/)
          for (let i = 0; i < words.length; i++) {
            if (words[i] === 'events' && i > 0) {
              const n = Number.parseInt(words[i - 1], 10)
              if (Number.isFinite(n)) eventsCount = n
            }
            if (words[i] === '->' && i > 0 && i + 1 < words.length) {
              const b = Number.parseInt(words[i - 1].replace('(', ''), 10)
              const a = Number.parseInt(words[i + 1], 10)
              if (Number.isFinite(b)) beforeTok = b
              if (Number.isFinite(a)) afterTok = a
            }
          }
          setLiveTimeline((prev) => [
            ...prev.map((entry) =>
              entry.kind === 'thinking' && entry.active ? { ...entry, active: false } : entry,
            ),
            {
              id: `live-compact-${Date.now()}-${prev.length}`,
              kind: 'compaction',
              compactedEventsCount: eventsCount,
              estimatedTokensBefore: beforeTok,
              estimatedTokensAfter: afterTok,
              model: ev.model || undefined,
            },
          ])
        }
      },
      brainstorm_recorded: (ev, sid) => {
        if (!sid || ev.session_id !== sid) return
        loadSession(sid, { preserveLive: true })
      },
      plan_updated: (ev, sid) => {
        if (!sid || ev.session_id !== sid) return
        loadSession(sid, { preserveLive: true })
      },
      clarification_requested: (ev, sid) => {
        if (!ev.clarification) return
        emitDedupedToast(
          `clarify:${ev.clarification.id || ev.clarification.question}`,
          `Question: ${ev.clarification.title || ev.clarification.question}`,
          'info',
          'clarifications',
        )
        if (sid && ev.clarification.session_id === sid) {
          setPendingClarifications((prev) =>
            prev.some((c) => c.id === ev.clarification.id) ? prev : [...prev, ev.clarification],
          )
        }
      },
      clarification_resolved: (ev) => {
        setPendingClarifications((prev) => prev.filter((c) => c.id !== ev.clarification_id))
      },
      subagent_spawned: (ev) => {
        if (!ev.agent) return
        const rec: SubagentRecord = ev.agent
        setSubagents((prev) => [rec, ...prev.filter((a) => a.id !== rec.id)].slice(0, 40))
      },
      subagent_completed: (ev) => {
        if (!ev.agent) return
        const rec: SubagentRecord = ev.agent
        setSubagents((prev) => {
          const exists = prev.some((a) => a.id === rec.id)
          return exists
            ? prev.map((a) => (a.id === rec.id ? rec : a))
            : [rec, ...prev].slice(0, 40)
        })
      },
      session_tasks_updated: (ev, sid) => {
        if (!sid || ev.session_id !== sid || !Array.isArray(ev.tasks)) return
        for (const task of ev.tasks as SessionTask[]) {
          const st = String(task.status || '').toLowerCase()
          if ((st === 'completed' || st === 'done') && task.id && !completedTaskIds.has(task.id)) {
            completedTaskIds.add(task.id)
            lastTaskCompletedToastAt = Date.now()
            emitDedupedToast(
              `task_done:${task.id}`,
              `Task completed: ${task.title || 'Task'}`,
              'success',
              'task_completed',
            )
          }
        }
        setSessionTasks(ev.tasks)
      },
      checkpoint_created: (ev, sid) => {
        if (!sid || !ev.checkpoint || ev.checkpoint.session_id !== sid) return
        const cp: WorkspaceCheckpoint = ev.checkpoint
        setSessionCheckpoints((prev) => [cp, ...prev.filter((c) => c.id !== cp.id)].slice(0, 30))
      },
      session_rewound: (ev, sid) => {
        if (!sid || !ev.report || ev.report.session_id !== sid) return
        loadSession(sid)
      },
      plan_approved: (ev, sid) => {
        setSessions((prev) =>
          prev.map((s) =>
            s.id === ev.session_id ? { ...s, permission_mode: ev.new_mode } : s,
          ),
        )
        if (sid && ev.session_id === sid) {
          toast(`Plan approved (${ev.new_mode})`, 'success')
        }
      },
      mcp_servers_updated: (ev) => {
        if (Array.isArray(ev.servers)) {
          setMcpServers(ev.servers)
        }
      },
      skill_updated: () => {
        setSkillVersion((v) => v + 1)
      },
      log: (ev) => {
        pendingLogs.push(ev)
        if (pendingLogs.length > 120) pendingLogs = pendingLogs.slice(-120)
        scheduleFlush()
      },
    }

    let es: EventSource | null = null
    let hidePauseTimer: number | null = null
    let openedOnce = false

    const connectSse = () => {
      if (es) return
      const nextEs = new EventSource('/api/events')
      nextEs.onopen = () => {
        if (openedOnce) {
          api<Session[]>('/api/sessions').then(setSessions).catch(() => {})
          api<BackgroundJob[]>('/api/jobs').then(setJobs).catch(() => {})
          api<DaemonTelemetry>('/api/telemetry').then(setTelemetry).catch(() => {})
          if (activeSidRef.current) {
            void loadSession(activeSidRef.current, { silent: true })
          }
        }
        openedOnce = true
      }
      nextEs.onmessage = (msg) => {
        try {
          const ev = JSON.parse(msg.data)
          handlers[ev.event]?.(ev, activeSidRef.current)
        } catch {
          /* ignore malformed SSE frame */
        }
      }
      es = nextEs
    }

    const onVisibilityChange = () => {
      if (!isZenkoDesktop()) return
      if (document.visibilityState === 'hidden') {
        if (hidePauseTimer !== null) window.clearTimeout(hidePauseTimer)
        // Pause idle SSE stream after 15s hidden in tray to eliminate background WebKit wakeups.
        hidePauseTimer = window.setTimeout(() => {
          hidePauseTimer = null
          if (document.visibilityState === 'hidden' && !isRunningRef.current && es) {
            es.close()
            es = null
          }
        }, 15_000)
      } else {
        if (hidePauseTimer !== null) {
          window.clearTimeout(hidePauseTimer)
          hidePauseTimer = null
        }
        if (!es) {
          connectSse()
        }
      }
    }

    connectSse()
    document.addEventListener('visibilitychange', onVisibilityChange)
    return () => {
      document.removeEventListener('visibilitychange', onVisibilityChange)
      if (hidePauseTimer !== null) window.clearTimeout(hidePauseTimer)
      resetSseBuffersRef.current = null
      if (flushRafId !== null) window.cancelAnimationFrame(flushRafId)
      es?.close()
      es = null
    }
  }, [authorized, loaded, loadSession, toast])

  // Refresh live AI Persona / USER.md greeting whenever returning to an empty chat or after a turn settles
  useEffect(() => {
    if (!authorized || !loaded) return
    if (isRunning) return
    let alive = true
    api<PersonaGreetingSnapshot>('/api/chat/greeting')
      .then((snap) => {
        if (!alive || !snap) return
        setPersonaGreeting(snap)
        const curUi = uiRef.current
        if (curUi && snap.allow_agent) {
          const curChat = curUi.components.chat_page
          const nextTitle = snap.custom_title ?? ''
          const nextSub = snap.custom_subtitle ?? ''
          if (
            (curChat.empty_greeting_title || '') !== nextTitle ||
            (curChat.empty_greeting_subtitle || '') !== nextSub ||
            curChat.empty_greeting_mode !== snap.mode ||
            (curChat.empty_subtitle_variant || 'classic') !== snap.subtitle_variant
          ) {
            const synced: UiCustomization = structuredClone(curUi)
            synced.components.chat_page.empty_greeting_title = nextTitle
            synced.components.chat_page.empty_greeting_subtitle = nextSub
            synced.components.chat_page.empty_greeting_mode = snap.mode as any
            synced.components.chat_page.empty_subtitle_variant = snap.subtitle_variant as any
            uiRef.current = synced
            setUi(synced)
          }
        }
      })
      .catch(() => {})
    return () => {
      alive = false
    }
  }, [authorized, loaded, activeView, activeSessionId, isRunning])

  // Live UI Customization patcher (pure state update + synchronous DOM apply + debounced SQLite persist)
  const patchUi = useCallback((mutator: (draft: UiCustomization) => void) => {
    const prev = uiRef.current
    if (!prev) return
    const next: UiCustomization = structuredClone(prev)
    mutator(next)
    uiRef.current = next
    setUi(next)
    applyUiCustomization(next)
    window.clearTimeout(saveUiTimer.current)
    saveUiTimer.current = window.setTimeout(() => {
      api('/api/ui/active', { method: 'PUT', body: JSON.stringify(next) }).catch(() => {})
    }, 220)
  }, [])

  const applyChatUiPreset = useCallback(
    (preset: ChatUiStylePreset) => {
      patchUi((draft) => {
        for (const entry of preset.entries) {
          setByPath(draft, entry.path, entry.value)
        }
        for (const toggle of preset.toggles) {
          setByPath(draft, toggle.path, toggle.value)
        }
      })
      toast(`Chat style: ${preset.label}`, 'success')
    },
    [patchUi, toast],
  )

  const replaceUiConfig = useCallback((nextRaw: UiCustomization) => {
    const normalized = normalizeUiCustomization(nextRaw)
    uiRef.current = normalized
    setUi(normalized)
    applyUiCustomization(normalized)
    window.clearTimeout(saveUiTimer.current)
    saveUiTimer.current = window.setTimeout(() => {
      api('/api/ui/active', { method: 'PUT', body: JSON.stringify(normalized) }).catch(() => {})
    }, 150)
  }, [])

  const selectPreset = useCallback(
    async (presetId: string, mode?: 'dark' | 'light') => {
      // Optimistically apply CSS tokens synchronously so BeUI ThemeToggle's
      // View Transitions API circle-blur animation snapshots old vs new DOM cleanly!
      const family = presets.find((p) => p.id === presetId)
      const prev = uiRef.current
      if (family && prev) {
        const targetMode: 'dark' | 'light' = mode ?? (prev.mode === 'light' ? 'light' : 'dark')
        const sw = targetMode === 'light' ? family.light : family.dark
        const isLight = targetMode === 'light'
        const optimistic: UiCustomization = {
          ...prev,
          mode: targetMode,
          preset_id: family.id,
          colors: {
            background: sw.bg,
            surface: sw.surface,
            card: sw.card,
            border: sw.border,
            foreground: sw.fg,
            muted: sw.muted,
            primary: sw.primary,
            primary_foreground: sw.primary_fg,
            accent: sw.primary,
            destructive: isLight ? '#dc2626' : '#ef4444',
            success: isLight ? '#16a34a' : '#22c55e',
            warning: isLight ? '#d97706' : '#f59e0b',
          },
        }
        uiRef.current = optimistic
        setUi(optimistic)
        applyUiCustomization(optimistic)
      }

      try {
        const qs = mode ? `?mode=${encodeURIComponent(mode)}` : ''
        const res = await api<UiProfile>(
          `/api/ui/preset/${encodeURIComponent(presetId)}${qs}`,
          { method: 'POST' },
        )
        // Wait for any in-flight Dark/Light View Transition to complete before updating React
        // state or mounting a toast so nothing interrupts the reveal animation mid-flight.
        await waitForActiveThemeTransition()
        if (res.config) {
          const normalized = normalizeUiCustomization(res.config)
          const sameApplied =
            uiRef.current?.preset_id === normalized.preset_id &&
            uiRef.current?.mode === normalized.mode &&
            uiRef.current?.colors.background === normalized.colors.background &&
            uiRef.current?.colors.accent === normalized.colors.accent
          uiRef.current = normalized
          if (!sameApplied) {
            setUi(normalized)
            applyUiCustomization(normalized)
          }
          const label =
            presets.find((p) => p.id === normalized.preset_id)?.label ||
            normalized.preset_id.split('_').join(' ')
          toast(`Theme: ${label} (${normalized.mode})`, 'success')
        }
      } catch (e: any) {
        toast(e.message, 'error')
      }
    },
    [presets, toast],
  )

  const activeSession =
    (isTemporaryChat && temporarySession?.id === activeSessionId ? temporarySession : null) ||
    sessions.find((s) => s.id === activeSessionId) ||
    null

  const liveConnectors = useMemo<UiStacksConnectorItem[]>(() => {
    const items: UiStacksConnectorItem[] = []
    const mcpCount = mcpServers.length
    items.push({
      id: 'mcp',
      label: mcpCount > 0 ? `MCP (${mcpCount})` : 'MCP',
      detail: mcpCount > 0 ? mcpServers.map((m) => m.name).slice(0, 2).join(', ') : 'None',
      kind: 'mcp',
      active: mcpCount > 0,
    })
    const activeSearch =
      webSearchProviders.find((p) => p.id === config?.web_search?.provider)?.label ||
      (hasBraveSearchKey ? 'Brave' : hasTavilySearchKey ? 'Tavily' : 'ZSearch')
    items.push({
      id: 'search',
      label: activeSearch,
      detail: 'Web',
      kind: 'search',
      active: true,
    })
    items.push({
      id: 'browser',
      label: 'ZBrowser',
      detail: config?.browser?.engine || 'native',
      kind: 'browser',
      active: config?.browser?.enabled !== false,
    })
    if (hasTelegram || telemetry?.telegram_connected) {
      items.push({
        id: 'telegram',
        label: 'Telegram',
        detail: telemetry?.telegram_connected ? 'live' : 'configured',
        kind: 'telegram',
        active: Boolean(telemetry?.telegram_connected || hasTelegram),
      })
    }
    const activeLspCount = lspActive.filter((l) => l.running).length
    if (activeLspCount > 0 || lspRegistry.length > 0) {
      items.push({
        id: 'lsp',
        label: activeLspCount > 0 ? `LSP (${activeLspCount})` : 'LSP',
        detail: activeLspCount > 0 ? 'warm' : 'ready',
        kind: 'lsp',
        active: activeLspCount > 0,
      })
    }
    return items
  }, [
    mcpServers,
    webSearchProviders,
    config?.web_search?.provider,
    config?.browser?.engine,
    config?.browser?.enabled,
    hasBraveSearchKey,
    hasTavilySearchKey,
    hasTelegram,
    telemetry?.telegram_connected,
    lspActive,
    lspRegistry.length,
  ])

  const cleanupEphemeralIfAny = useCallback(async () => {
    const tempId = temporarySession?.id
    if (!tempId) return
    setTemporarySession(null)
    try {
      await api(`/api/sessions/${encodeURIComponent(tempId)}`, { method: 'DELETE' })
    } catch {
      /* already cleaned up */
    }
  }, [temporarySession])

  const switchToSession = useCallback(
    (nextId: string | null) => {
      prevSessionBeforeTempRef.current = null
      if (isTemporaryChat) {
        void cleanupEphemeralIfAny()
        setIsTemporaryChat(false)
      }
      loadSessionSeqRef.current += 1
      loadSessionAbortRef.current?.abort()
      resetSseBuffersRef.current?.()
      setDraftPolicy(null)
      setLiveTurnError(null)
      setStoppedRun(null)
      setActiveView('chat')
      activeSidRef.current = nextId
      setActiveSessionId(nextId)
      setLiveThinking('')
      setLiveText('')
      setLiveTools([])
      setLiveTimeline([])
      setLiveOrchestrator(null)
      setBranchParent(undefined)

      if (nextId) {
        const cached = getCachedSession(nextId)
        if (cached) {
          // Instant 0ms session switch from client LRU cache + silent SWR background sync!
          loadedSidRef.current = nextId
          const running =
            cached.session.status === 'running' || cached.session.status === 'waiting_approval'
          setEvents(cached.events)
          setSiblings(cached.siblings)
          setPendingApprovals(cached.pending_approvals)
          setPendingClarifications(cached.pending_clarifications || [])
          setQueuedPrompts(cached.queued_prompts || [])
          setSessionTasks(cached.tasks || [])
          setSessionCheckpoints(cached.checkpoints || [])
          isRunningRef.current = running
          setIsRunning(running)
          if (!running) setTurnStartedAt(null)
          setIsSessionLoading(false)
          void loadSession(nextId, { silent: true })
          return
        }
        setEvents([])
        setSiblings({})
        setPendingApprovals([])
        setPendingClarifications([])
        setQueuedPrompts([])
        setSessionTasks([])
        setSessionCheckpoints([])
        isRunningRef.current = false
        setIsRunning(false)
        setTurnStartedAt(null)
        setIsSessionLoading(true)
        void loadSession(nextId)
      } else {
        setEvents([])
        setSiblings({})
        setPendingApprovals([])
        setPendingClarifications([])
        setQueuedPrompts([])
        setSessionTasks([])
        setSessionCheckpoints([])
        isRunningRef.current = false
        setIsRunning(false)
        setTurnStartedAt(null)
        loadedSidRef.current = null
        setIsSessionLoading(false)
      }
    },
    [isTemporaryChat, cleanupEphemeralIfAny, loadSession],
  )

  const handleToggleTemporaryChat = useCallback(
    async (nextTemp: boolean) => {
      if (nextTemp === isTemporaryChat) return
      const currentSid = activeSidRef.current
      if (nextTemp) {
        prevSessionBeforeTempRef.current =
          currentSid && currentSid !== temporarySession?.id ? currentSid : null
      }
      loadSessionSeqRef.current += 1
      loadSessionAbortRef.current?.abort()
      resetSseBuffersRef.current?.()
      setLiveTurnError(null)
      setStoppedRun(null)
      setBranchParent(undefined)
      setEvents([])
      setSiblings({})
      setPendingApprovals([])
      setPendingClarifications([])
      setQueuedPrompts([])
      setSessionTasks([])
      setSessionCheckpoints([])
      setLiveThinking('')
      setLiveText('')
      setLiveTools([])
      setLiveTimeline([])
      setLiveOrchestrator(null)
      setIsRunning(false)
      setTurnStartedAt(null)
      if (!nextTemp) {
        await cleanupEphemeralIfAny()
        const restoreId = prevSessionBeforeTempRef.current
        prevSessionBeforeTempRef.current = null
        const canRestore = Boolean(restoreId && sessions.some((s) => s.id === restoreId))
        setIsTemporaryChat(false)
        setActiveView('chat')
        if (canRestore && restoreId) {
          activeSidRef.current = restoreId
          setActiveSessionId(restoreId)
          void loadSession(restoreId)
          toast('Returned to your previous session', 'info')
        } else {
          activeSidRef.current = null
          setActiveSessionId(null)
          toast('Switched back to saved sessions', 'info')
        }
        return
      }
      activeSidRef.current = null
      setActiveSessionId(null)
      setIsTemporaryChat(true)
      setActiveView('chat')
      toast('Temporary Chat enabled — stays out of sidebar history', 'info')
    },
    [isTemporaryChat, temporarySession?.id, sessions, cleanupEphemeralIfAny, loadSession, toast],
  )

  const handlePromoteTemporaryChat = useCallback(async () => {
    const tempId = temporarySession?.id || (isTemporaryChat ? activeSessionId : null)
    if (!tempId) {
      setIsTemporaryChat(false)
      return
    }
    try {
      const res = await api<{ ok: boolean; session?: Session }>(
        `/api/sessions/${encodeURIComponent(tempId)}`,
        {
          method: 'PATCH',
          body: JSON.stringify({ promote_ephemeral: true }),
        },
      )
      const saved = res.session || (temporarySession ? { ...temporarySession, channel: 'webui' } : null)
      if (saved) {
        setSessions((prev) => [saved, ...prev.filter((s) => s.id !== saved.id)])
      }
      setTemporarySession(null)
      prevSessionBeforeTempRef.current = null
      setIsTemporaryChat(false)
      toast('Saved temporary chat into session history', 'success')
    } catch (e: any) {
      toast(e?.message || 'Failed to save temporary chat', 'error')
    }
  }, [temporarySession, isTemporaryChat, activeSessionId, toast])
  const activeProvider = config?.provider?.kind || providers[0]?.id || 'openrouter'
  const activeProviderDesc = providers.find((p) => p.id === activeProvider)
  const activeProviderIsLocalOrCustom = Boolean(
    activeProviderDesc?.is_local_free || activeProvider === 'custom',
  )
  const modelsMatchActiveProvider = Boolean(
    modelsProvider && modelsProvider.toLowerCase() === activeProvider.toLowerCase(),
  )
  const activeProviderModels = useMemo(
    () => (modelsMatchActiveProvider ? models : []),
    [modelsMatchActiveProvider, models],
  )
  const activeModel = resolveEffectiveActiveModel(
    activeSession?.model_override,
    config?.provider?.lead_model,
    models,
    modelsMatchActiveProvider,
    activeProvider,
    activeProviderIsLocalOrCustom,
    Array.isArray(config?.provider?.local_runtimes) ? config.provider.local_runtimes : [],
  )
  const explicitSessionModelOverride =
    activeModel && activeModel !== (config?.provider?.lead_model || '').trim()
      ? activeModel
      : undefined
  const activePolicy: PermissionMode =
    activeSession?.permission_mode || draftPolicy || config?.policy?.mode || 'autonomous'
  const streamingEnabled = config?.provider?.enable_streaming ?? true

  const handleChangePermission = useCallback(
    async (p: PermissionMode) => {
      if (!activeSessionId) {
        setDraftPolicy(p)
        toast(`Execution policy: ${p}`, 'info')
        return
      }
      try {
        await api(`/api/sessions/${encodeURIComponent(activeSessionId)}`, {
          method: 'PATCH',
          body: JSON.stringify({ permission_mode: p }),
        })
        setSessions((prev) =>
          prev.map((s) => (s.id === activeSessionId ? { ...s, permission_mode: p } : s)),
        )
        toast(`Execution policy: ${p}`, 'info')
      } catch (e: any) {
        toast(e?.message || 'Failed to update permission mode', 'error')
      }
    },
    [activeSessionId, toast],
  )

  const handleToggleStreaming = useCallback(async () => {
    try {
      const next = !streamingEnabled
      const res = await api<{ ok: boolean; config?: any }>('/api/setup/streaming', {
        method: 'PATCH',
        body: JSON.stringify({ enable_streaming: next }),
      })
      if (res.config) setConfig(res.config)
      toast(`Live response streaming ${next ? 'ON' : 'OFF'}`, 'info')
    } catch (e: any) {
      toast(e?.message || 'Failed to toggle streaming', 'error')
    }
  }, [streamingEnabled, toast])

  const patchChatOrganization = useCallback(
    async (
      id: string,
      patch: {
        title?: string
        project_id?: string
        clear_project?: boolean
        pinned?: boolean
        locked?: boolean
        archived?: boolean
      },
      successMsg?: string,
    ) => {
      try {
        const res = await api<{ ok: boolean; session?: Session }>(
          `/api/sessions/${encodeURIComponent(id)}`,
          {
            method: 'PATCH',
            body: JSON.stringify(patch),
          },
        )
        if (res.session) {
          const updated = res.session
          setSessions((prev) => prev.map((s) => (s.id === id ? updated : s)))
        }
        if (successMsg) toast(successMsg, 'info')
      } catch (e: any) {
        toast(e?.message || 'Failed to update chat', 'error')
      }
    },
    [toast],
  )

  const handleCreateProject = useCallback(
    async (name: string, icon: string): Promise<ChatProject | null> => {
      try {
        const created = await api<ChatProject>('/api/projects', {
          method: 'POST',
          body: JSON.stringify({ name, icon }),
        })
        setProjects((prev) => [...prev, created])
        toast(`Created project "${created.name}"`, 'success')
        return created
      } catch (e: any) {
        toast(e?.message || 'Failed to create project', 'error')
        return null
      }
    },
    [toast],
  )

  const handleUpdateProject = useCallback(
    async (id: string, patch: { name?: string; icon?: string }) => {
      try {
        const updated = await api<ChatProject>(`/api/projects/${encodeURIComponent(id)}`, {
          method: 'PATCH',
          body: JSON.stringify(patch),
        })
        setProjects((prev) => prev.map((p) => (p.id === id ? updated : p)))
        toast(`Updated project "${updated.name}"`, 'info')
      } catch (e: any) {
        toast(e?.message || 'Failed to update project', 'error')
      }
    },
    [toast],
  )

  const handleDeleteProject = useCallback(
    async (id: string) => {
      try {
        await api(`/api/projects/${encodeURIComponent(id)}`, { method: 'DELETE' })
        setProjects((prev) => prev.filter((p) => p.id !== id))
        setSessions((prev) =>
          prev.map((s) => (s.project_id === id ? { ...s, project_id: null } : s)),
        )
        toast('Project removed (chats kept in Chats)', 'info')
      } catch (e: any) {
        toast(e?.message || 'Failed to delete project', 'error')
      }
    },
    [toast],
  )

  const handleNewChatInProject = useCallback(
    async (projectId: string) => {
      try {
        if (isTemporaryChat) {
          prevSessionBeforeTempRef.current = null
          void cleanupEphemeralIfAny()
          setIsTemporaryChat(false)
        }
        const created = await api<Session>('/api/sessions', {
          method: 'POST',
          body: JSON.stringify({
            title: 'New Chat',
            project_id: projectId,
            ...(explicitSessionModelOverride ? { model_override: explicitSessionModelOverride } : {}),
          }),
        })
        setSessions((prev) => [created, ...prev])
        activeSidRef.current = created.id
        setActiveSessionId(created.id)
        setEvents([])
        setSiblings({})
        setPendingApprovals([])
        setPendingClarifications([])
        setQueuedPrompts([])
        setSessionTasks([])
        setSessionCheckpoints([])
        setLiveThinking('')
        setLiveText('')
        setLiveTools([])
        setLiveTimeline([])
        setLiveOrchestrator(null)
        setIsRunning(false)
        setTurnStartedAt(null)
        setBranchParent(undefined)
        setActiveView('chat')
      } catch (e: any) {
        toast(e?.message || 'Failed to create chat in project', 'error')
      }
    },
    [isTemporaryChat, cleanupEphemeralIfAny, explicitSessionModelOverride, toast],
  )

  const sendMessage = async (overrideText?: string, overrideParentId?: string | null) => {
    const draft = getComposerDraft()
    const text = (overrideText ?? draft).trim()
    const outgoingAttachments = overrideText === undefined ? composerAttachments : []
    if (!text && outgoingAttachments.length === 0) return
    lastPromptRef.current =
      text ||
      (outgoingAttachments[0] ? `Attached: ${outgoingAttachments[0].name}` : '')
    setLiveTurnError(null)
    setStoppedRun(null)
    const wasRunning = isRunning
    const restoreComposer = overrideText === undefined ? draft : undefined
    const restoreAttachments = overrideText === undefined ? outgoingAttachments : undefined
    let sid = activeSessionId
    try {
      if (!sid) {
        const created = await api<Session>('/api/sessions', {
          method: 'POST',
          body: JSON.stringify({
            title: isTemporaryChat ? 'Temporary Chat' : 'New Chat',
            ephemeral: isTemporaryChat,
            ...(draftPolicy ? { permission_mode: draftPolicy } : {}),
            ...(explicitSessionModelOverride ? { model_override: explicitSessionModelOverride } : {}),
          }),
        })
        setDraftPolicy(null)
        if (isTemporaryChat) {
          setTemporarySession(created)
        } else {
          setSessions((prev) => [created, ...prev])
        }
        // Update ref synchronously BEFORE POST /messages so early SSE deltas are never dropped!
        activeSidRef.current = created.id
        setActiveSessionId(created.id)
        sid = created.id
      }
      if (!wasRunning) {
        setIsRunning(true)
        setTurnStartedAt(Date.now())
        setLiveThinking('')
        setLiveText('')
        setLiveTools([])
        setLiveTimeline([])
        setLiveOrchestrator(null)
      }
      const payload: any = {
        text,
        mode: 'auto',
        ...(activeModel ? { model: activeModel } : {}),
        ...(outgoingAttachments.length > 0
          ? {
              attachments: outgoingAttachments.map((a) => ({
                name: a.name,
                mime_type: a.mime_type,
                size_bytes: a.size_bytes,
                kind: a.kind,
                ...(a.data_base64 ? { data_base64: a.data_base64 } : {}),
                ...(a.text_content ? { text_content: a.text_content } : {}),
                ...(a.workspace_path ? { workspace_path: a.workspace_path } : {}),
              })),
            }
          : {}),
      }
      const effectiveParent = overrideParentId !== undefined ? overrideParentId : branchParent
      if (effectiveParent !== undefined) {
        payload.parent_event_id = effectiveParent
        if (overrideParentId === undefined) setBranchParent(undefined)
      }
      const res = await api<{
        steered?: boolean
        queued?: boolean
        queued_count?: number
        dispatch_mode?: string
      }>(`/api/sessions/${encodeURIComponent(sid)}/messages`, {
        method: 'POST',
        body: JSON.stringify(payload),
      })
      if (overrideText === undefined) {
        setComposerDraft('')
        setComposerAttachments([])
      }
      if (res.steered) {
        toast('Steered active orchestrator live', 'info')
      } else if (res.queued) {
        toast(`Queued follow-up (#${res.queued_count ?? 1})`, 'info')
      }
    } catch (e: any) {
      if (!wasRunning) {
        setIsRunning(false)
        setTurnStartedAt(null)
      }
      if (restoreComposer !== undefined) {
        setComposerDraft((cur) => (cur === '' ? restoreComposer : cur))
      }
      if (restoreAttachments !== undefined && restoreAttachments.length > 0) {
        setComposerAttachments((cur) => (cur.length === 0 ? restoreAttachments : cur))
      }
      toast(e?.message || 'Failed to send message', 'error')
    }
  }

  const activeZMode = (config?.context?.zmode as ZMode) || 'balanced'
  const activeConciseMode = (config?.context?.concise_mode as ConciseMode) || 'lite'
  const activeThinkingEffort = (config?.provider?.reasoning_effort as ReasoningEffort | null | undefined) ?? null
  const readLessEnabled = config?.context?.read_less !== false
  const autoClarityEnabled = config?.context?.auto_clarity !== false

  const applyThinkingEffort = async (effort: ReasoningEffort | null) => {
    try {
      let sid = activeSessionId
      if (!sid) {
        const created = await api<Session>('/api/sessions', {
          method: 'POST',
          body: JSON.stringify({ title: 'New Chat' }),
        })
        setSessions((prev) => [created, ...prev])
        activeSidRef.current = created.id
        setActiveSessionId(created.id)
        sid = created.id
      }
      const res = await api<{ ok: boolean; config?: any }>(
        `/api/sessions/${encodeURIComponent(sid)}`,
        {
          method: 'PATCH',
          body: JSON.stringify({ reasoning_effort: effort ?? 'auto' }),
        },
      )
      if (res.config) setConfig(res.config)
      const label =
        thinkingLevels.find((l) => l.effort === effort)?.label ||
        (effort === 'low'
          ? 'Fast'
          : effort === 'medium'
            ? 'Balanced'
            : effort === 'high'
              ? 'Deep'
              : effort === 'max'
                ? 'Max'
                : 'Auto')
      toast(`Thinking · ${label}`, 'info')
    } catch (e: any) {
      toast(e?.message || 'Failed to update thinking level', 'error')
    }
  }

  const applyZMode = async (mode: ZMode) => {
    try {
      const res = await api<{
        ok: boolean
        zmode?: ZMode
        zmode_customized?: boolean
        context?: any
        economy?: any
      }>('/api/context/zmode', {
        method: 'PATCH',
        body: JSON.stringify({
          zmode: mode,
          session_id: activeSessionId || undefined,
        }),
      })
      setConfig((prev: any) =>
        prev
          ? {
              ...prev,
              ...(res.context ? { context: res.context } : {}),
              ...(res.economy ? { economy: res.economy } : {}),
            }
          : prev,
      )
      setZModeCustomized(Boolean(res.zmode_customized))
      const label = zmodes.find((m) => m.id === mode)?.label || mode
      toast(`ZMode · ${label}`, 'info')
    } catch (e: any) {
      toast(e?.message || 'Failed to switch ZMode', 'error')
    }
  }

  const updateConciseSettings = async (patch: {
    concise_mode?: ConciseMode
    read_less?: boolean
    auto_clarity?: boolean
  }) => {
    try {
      const res = await api<{ ok: boolean; context?: any; zmode_customized?: boolean }>(
        '/api/context/concise',
        {
          method: 'PATCH',
          body: JSON.stringify({
            ...patch,
            session_id: activeSessionId || undefined,
          }),
        },
      )
      if (res.context) {
        setConfig((prev: any) => (prev ? { ...prev, context: res.context } : prev))
      }
      if (typeof res.zmode_customized === 'boolean') {
        setZModeCustomized(res.zmode_customized)
      }
      if (patch.concise_mode !== undefined) {
        const label =
          conciseModes.find((m) => m.id === patch.concise_mode)?.label || patch.concise_mode
        toast(
          patch.concise_mode === 'off' ? 'Concise Prose OFF' : `Concise Prose · ${label}`,
          'info',
        )
      } else if (patch.read_less !== undefined) {
        toast(`Read-Less Compression ${patch.read_less ? 'ON' : 'OFF'}`, 'info')
      } else if (patch.auto_clarity !== undefined) {
        toast(`Auto-Clarity ${patch.auto_clarity ? 'ON' : 'OFF'}`, 'info')
      }
    } catch (e: any) {
      toast(e?.message || 'Failed to update context settings', 'error')
    }
  }

  const runningJobsCount = jobs.filter((j) => j.status === 'running').length
  const runningSubagentsCount = subagents.filter((a) => a.status === 'running').length
  const activeBgCount = runningJobsCount + runningSubagentsCount
  const isOrchestratingBg = Boolean(
    activeSessionId &&
      (jobs.some((j) => j.status === 'running' && j.session_id === activeSessionId) ||
        subagents.some((a) => a.status === 'running' && a.parent_session_id === activeSessionId) ||
        liveTools.some(
          (t) =>
            t.status === 'running' &&
            (t.tool_name.startsWith('job_') ||
              t.tool_name.startsWith('agent_') ||
              t.tool_name === 'spawn_agent' ||
              t.tool_name === 'task_manage'),
        )),
  )

  if (!loaded || !ui) {
    return <div className="flex h-full items-center justify-center bg-[var(--bg)] text-sm text-[var(--muted)]">Loading Zenko...</div>
  }

  if (!authorized) {
    return (
      <Suspense fallback={null}>
        <LoginGate onLoggedIn={bootstrap} />
      </Suspense>
    )
  }

  const activeTitlebarContext =
    activeView === 'chat'
      ? activeSession?.title?.trim() || 'New Chat'
      : activeView === 'appearance'
        ? 'Customization Studio'
        : activeView === 'telemetry'
          ? 'Dashboard & Telemetry'
          : activeView === 'graph'
            ? 'Knowledge Graph'
            : activeView === 'memory'
              ? 'Memory & Brain'
              : activeView === 'automation'
                ? 'Automation & Workflows'
                : activeView === 'gateways'
                  ? 'Gateways & Channels'
                  : 'Settings & Setup'

  const chatZoomPercent = clampChatZoom(ui.layout?.chat_zoom_percent)
  const sidebarVisibleOnPage =
    activeView !== 'appearance' &&
    activeView !== 'setup' &&
    activeView !== 'graph' &&
    activeView !== 'telemetry'

  return (
    <ZenkoIconProvider value={ui.icons}>
    <ZenkoTooltipProvider
      surface={ui.surface}
      override={{ chromeClass: resolveComponentChrome(ui.components.chat_page, 'hover_hints') }}
    >
    <GlobalPreviewProvider ui={ui}>
    <div className="zenko-desktop-window-frame flex h-full w-full flex-col overflow-hidden bg-[var(--bg)] text-[var(--fg)]">
    <DesktopTitlebar
      ui={ui}
      contextLabel={activeTitlebarContext}
      sidebarVisible={sidebarVisibleOnPage && sidebarOpen}
      onChangeAppZoom={(nextPercent) => {
        patchUi((d) => {
          d.layout.app_zoom_percent = clampAppZoom(nextPercent)
        })
      }}
    />
    <div className="zenko-canvas relative flex min-h-0 w-full flex-1 overflow-hidden bg-[var(--bg)] text-[var(--fg)]">
      {/* Left Minimal Session Sidebar — hides automatically in full-screen Studios & canvases */}
      {sidebarVisibleOnPage && (
        <Sidebar
          open={sidebarOpen}
          onToggle={() => setSidebarOpen((o) => !o)}
          sessions={sessions}
          projects={projects}
          projectIcons={projectIcons}
          activeSessionId={activeSessionId}
          activeView={activeView}
          ui={ui}
          onSelectSession={(id) => switchToSession(id)}
          onNewSession={() => switchToSession(null)}
          onNewChatInProject={(projectId) => void handleNewChatInProject(projectId)}
          onClearActiveSession={() => {
            if (!activeSessionId) return
            setClearConfirmOpen(true)
          }}
          onPinChat={(id, pinned) =>
            void patchChatOrganization(id, { pinned }, pinned ? 'Chat pinned' : 'Chat unpinned')
          }
          onRenameChat={(id, title) =>
            void patchChatOrganization(id, { title }, 'Chat renamed')
          }
          onCopySessionId={(id) =>
            toast(
              `Copied session ID (${id.length > 14 ? `${id.slice(0, 14)}…` : id})`,
              'success',
            )
          }
          onMoveChatToProject={(id, projectId) =>
            void patchChatOrganization(
              id,
              projectId ? { project_id: projectId } : { clear_project: true },
              projectId ? 'Moved chat to project' : 'Removed chat from project',
            )
          }
          onCreateProject={handleCreateProject}
          onUpdateProject={(id, patch) => void handleUpdateProject(id, patch)}
          onDeleteProject={(id) => void handleDeleteProject(id)}
          onDeleteSession={async (id) => {
            try {
              await api(`/api/sessions/${encodeURIComponent(id)}`, { method: 'DELETE' })
              const remaining = sessions.filter((s) => s.id !== id)
              setSessions(remaining)
              if (activeSessionId === id) {
                const nextId = remaining[0]?.id || null
                switchToSession(nextId)
              }
            } catch (e: any) {
              toast(e?.message || 'Failed to delete chat', 'error')
            }
          }}
          onOpenSettings={() => {
            setSettingsJumpPageId(null)
            setActiveView('setup')
          }}
        />
      )}

      {/* Main Open Canvas — zero top header chrome, GPU-composited FLIP horizontal glide */}
      <GpuGlideMain
        sidebarOpen={sidebarOpen}
        sidebarVisible={sidebarVisibleOnPage}
        rightWidgetsOpen={rightWidgetsOpen}
        dockHidden={activeView === 'appearance' || activeView === 'setup'}
        dockStyle={ui.components.right_menubar.dock_style || 'floating_capsule'}
      >
        {activeView === 'chat' && (() => {
          const isEmptyChat =
            !isSessionLoading &&
            events.length === 0 &&
            !isRunning &&
            !liveText &&
            !liveThinking &&
            liveTools.length === 0
          const useCenteredEmptyComposer =
            isEmptyChat &&
            (ui.components.chat_page.chatcn_empty_state_align || 'center') === 'center'

          const sessionSubagents = subagents.filter(
            (a) => activeSessionId && a.parent_session_id === activeSessionId,
          )
          const sessionJobs = jobs.filter(
            (j) => activeSessionId && j.session_id === activeSessionId,
          )

          const handleApprovePlanAction = async (targetMode: 'autonomous' | 'balanced') => {
            if (!activeSessionId) return
            try {
              const res = await api<{ session: Session; task_count: number }>(
                `/api/sessions/${encodeURIComponent(activeSessionId)}/approve-plan`,
                {
                  method: 'POST',
                  body: JSON.stringify({
                    mode: targetMode,
                    execute_prompt:
                      targetMode === 'autonomous'
                        ? 'Plan approved. Proceed to execute the plan carefully and verify results.'
                        : null,
                  }),
                },
              )
              setSessions((prev) =>
                prev.map((s) => (s.id === activeSessionId ? res.session : s)),
              )
            } catch (e: any) {
              toast(e.message, 'error')
            }
          }

          const handleRetryTurnAction = () => {
            const lastUserEv = [...events]
              .reverse()
              .find((e) => e.role === 'user' && e.content_json?.text)
            const retryText =
              lastPromptRef.current ||
              lastUserEv?.content_json?.text ||
              'Please retry the previous step.'
            const retryParent =
              events.length > 0 && events[events.length - 1]?.role === 'user'
                ? (lastUserEv?.parent_id ?? null)
                : undefined
            setLiveTurnError((prev) => (prev ? { ...prev, retrying: true } : null))
            void sendMessage(String(retryText), retryParent)
          }

          const handleResolveApprovalAction = async (
            id: string,
            decision: 'approve' | 'deny' | 'always_allow',
          ) => {
            try {
              await api(`/api/approvals/${encodeURIComponent(id)}`, {
                method: 'POST',
                body: JSON.stringify({ decision }),
              })
              setPendingApprovals((prev) => prev.filter((a) => a.id !== id))
            } catch (e: any) {
              toast(e?.message || 'Failed to resolve approval', 'error')
            }
          }

          const handleResolveClarificationAction = async (
            id: string,
            resolution: AskUserResolution,
          ) => {
            try {
              await api(`/api/clarifications/${encodeURIComponent(id)}`, {
                method: 'POST',
                body: JSON.stringify(resolution),
              })
              setPendingClarifications((prev) => prev.filter((c) => c.id !== id))
            } catch (e: any) {
              toast(e?.message || 'Failed to submit response', 'error')
            }
          }

          const composerDrawerData: ComposerDrawerData = {
            pendingApprovals,
            onResolveApproval: handleResolveApprovalAction,
            pendingClarifications,
            onResolveClarification: handleResolveClarificationAction,
            permissionMode: activePolicy,
            isRunning,
            onApprovePlan: handleApprovePlanAction,
            liveTurnError,
            stoppedRun,
            activeModel,
            onRetryTurn: handleRetryTurnAction,
            onDismissTurnError: () => setLiveTurnError(null),
            onSwitchModel: () => setActiveView('setup'),
            onContinueStopped: () => {
              setStoppedRun(null)
              sendMessage('Continue from where you stopped.')
            },
            onDiscardStopped: () => setStoppedRun(null),
            queuedPrompts,
            branchEditBanner: branchParent !== undefined,
            onCancelBranchEdit: () => setBranchParent(undefined),
            sessionTasks,
            subagents: sessionSubagents,
            backgroundJobs: sessionJobs,
            onOpenSubagent: (agentId) => switchToSession(agentId),
            onKillSubagent: async (agentId) => {
              try {
                await api(`/api/agents/${encodeURIComponent(agentId)}`, { method: 'DELETE' })
                const res = await api<{ agents: SubagentRecord[] }>('/api/agents')
                setSubagents(res.agents || [])
                toast('Subagent terminated', 'info')
              } catch (e: any) {
                toast(e.message, 'error')
              }
            },
            onStopJob: async (jobId) => {
              try {
                await api(`/api/jobs/${encodeURIComponent(jobId)}/stop`, { method: 'POST' })
                const res = await api<{ jobs: BackgroundJob[] }>('/api/jobs')
                setJobs(res.jobs || [])
                toast('Background job stopped', 'info')
              } catch (e: any) {
                toast(e.message, 'error')
              }
            },
          }

          const hasActiveComposerDrawer = hasAnyActiveComposerDrawerSlot(
            composerDrawerData,
            ui.components.chat_page,
          )

          const promptComposerNode = (
            <ConnectedPromptComposer
              compactWrapper={useCenteredEmptyComposer}
              drawerData={composerDrawerData}
              attachments={composerAttachments}
              onAttachmentsChange={setComposerAttachments}
              onOpenLiveVoice={() => setLiveVoiceOpen(true)}
              onNotify={toast}
              onSend={() => sendMessage()}
              onStop={async () => {
                if (!activeSessionId) return
                const partial = liveTextRef.current.trim()
                try {
                  await api(`/api/sessions/${encodeURIComponent(activeSessionId)}/stop`, { method: 'POST' })
                  setIsRunning(false)
                  setLiveThinking('')
                  setLiveText('')
                  setLiveTools([])
                  setLiveTimeline([])
                  setStoppedRun({
                    words: partial ? partial.split(' ').filter(Boolean).slice(0, 60) : [],
                    reason: 'Stopped by user',
                  })
                } catch (e: any) {
                  toast(e?.message || 'Failed to stop active turn', 'error')
                }
              }}
              queuedPrompts={queuedPrompts}
              onCancelQueued={async (qid) => {
                if (!activeSessionId) return
                try {
                  await api(
                    `/api/sessions/${encodeURIComponent(activeSessionId)}/queue/${encodeURIComponent(qid)}`,
                    { method: 'DELETE' },
                  )
                  setQueuedPrompts((prev) => prev.filter((q) => q.id !== qid))
                } catch (e: any) {
                  toast(e.message, 'error')
                }
              }}
              onPromoteQueued={async (qid) => {
                if (!activeSessionId) return
                try {
                  const res = await api<{ steered: boolean }>(
                    `/api/sessions/${encodeURIComponent(activeSessionId)}/queue/${encodeURIComponent(qid)}/steer`,
                    { method: 'POST' },
                  )
                  setQueuedPrompts((prev) => prev.filter((q) => q.id !== qid))
                  if (res.steered) toast('Promoted queued prompt to live steer', 'info')
                } catch (e: any) {
                  toast(e.message, 'error')
                }
              }}
              isRunning={isRunning}
              isOrchestratingBg={isOrchestratingBg}
              contentWidth={ui.components.chat_page.content_width}
              themeMode={ui.mode === 'light' ? 'light' : 'dark'}
              activeProvider={activeProvider}
              activeModel={activeModel}
              providers={providers}
              zmodes={zmodes}
              zmode={activeZMode}
              zmodeCustomized={zmodeCustomized}
              onSelectZMode={applyZMode}
              thinkingLevels={thinkingLevels}
              thinkingEffort={activeThinkingEffort}
              onSelectThinkingEffort={applyThinkingEffort}
              configuredProviders={configuredProviders}
              models={activeProviderModels}
              favoriteModels={config?.provider?.favorite_models || []}
              onToggleFavoriteModel={async (entry) => {
                try {
                  const res = await api<{
                    ok: boolean
                    favorited: boolean
                    favorite_models: Array<{
                      provider_id: string
                      model_id: string
                      label?: string
                    }>
                  }>('/api/models/favorites/toggle', {
                    method: 'POST',
                    body: JSON.stringify(entry),
                  })
                  if (res.ok) {
                    setConfig((prev: any) =>
                      prev
                        ? {
                            ...prev,
                            provider: {
                              ...(prev.provider || {}),
                              favorite_models: res.favorite_models,
                            },
                          }
                        : prev,
                    )
                    const shortLabel = entry.label?.trim() || entry.model_id
                    toast(
                      res.favorited
                        ? `Starred ${shortLabel}`
                        : `Removed ${shortLabel} from favorites`,
                      'success',
                    )
                  }
                } catch (e: any) {
                  toast(e?.message || 'Failed to update favorite model', 'error')
                }
              }}
              onSelectProviderModel={async (providerId, modelId) => {
                try {
                  let sid = activeSessionId
                  if (!sid) {
                    const created = await api<Session>('/api/sessions', {
                      method: 'POST',
                      body: JSON.stringify({
                        title: isTemporaryChat ? 'Temporary Chat' : 'New Chat',
                        ephemeral: isTemporaryChat,
                      }),
                    })
                    if (isTemporaryChat) {
                      setTemporarySession(created)
                    } else {
                      setSessions((prev) => [created, ...prev])
                    }
                    activeSidRef.current = created.id
                    setActiveSessionId(created.id)
                    sid = created.id
                  }
                  const switchedProvider =
                    providerId.toLowerCase() !== activeProvider.toLowerCase()
                  const targetProvider = providers.find((p) => p.id === providerId)
                  const isLocalTarget =
                    Boolean(targetProvider?.is_local_free) || providerId === 'custom'
                  if (isLocalTarget) {
                    toast(`Starting / switching ${targetProvider?.label || providerId}…`, 'info')
                  }
                  const res = await api<{
                    ok: boolean
                    config?: any
                    session?: Session
                  }>(
                    `/api/sessions/${encodeURIComponent(sid)}`,
                    {
                      method: 'PATCH',
                      body: JSON.stringify({ provider_kind: providerId, model_override: modelId }),
                    },
                  )
                  const resolvedModel =
                    res.session?.model_override || res.config?.provider?.lead_model || modelId
                  if (res.config) setConfig(res.config)
                  if (switchedProvider) {
                    setModelsProvider('')
                  }
                  setSessions((prev) =>
                    prev.map((s) =>
                      s.id === sid
                        ? { ...s, model_override: resolvedModel }
                        : switchedProvider
                          ? { ...s, model_override: null }
                          : s,
                    ),
                  )
                  setTemporarySession((prev) =>
                    prev
                      ? prev.id === sid
                        ? { ...prev, model_override: resolvedModel }
                        : switchedProvider
                          ? { ...prev, model_override: null }
                          : prev
                      : prev,
                  )
                  api<ModelInfo[]>(
                    `/api/models?provider=${encodeURIComponent(providerId)}&refresh=true`,
                  )
                    .then((list) => {
                      setModels(list)
                      setModelsProvider(providerId)
                    })
                    .catch(() => {})
                  const label = targetProvider?.label || providerId
                  const displayModel = resolvedModel.includes('/')
                    ? resolvedModel.split('/').pop() || resolvedModel
                    : resolvedModel
                  toast(`Active: ${label} · ${displayModel}`, 'success')
                } catch (e: any) {
                  toast(e?.message || 'Failed to switch model', 'error')
                }
              }}
              permissionMode={activePolicy}
              onChangePermission={handleChangePermission}
              streamingEnabled={streamingEnabled}
              onToggleStreaming={handleToggleStreaming}
              activeSessionId={activeSessionId}
              totalTokens={activeSession?.total_tokens ?? 0}
              liveContextTokens={
                activeSessionId ? (liveContextBySession[activeSessionId]?.used ?? 0) : 0
              }
              liveContextRev={
                activeSessionId ? (liveContextBySession[activeSessionId]?.rev ?? 0) : 0
              }
              branchEditBanner={branchParent !== undefined}
              onCancelBranchEdit={() => setBranchParent(undefined)}
              onOpenSettings={() => setActiveView('setup')}
              connectors={liveConnectors}
              onSelectConnector={() => setActiveView('setup')}
              composerStyle={ui.components.composer}
              chatSlot={ui.components.chat_page}
              sessionTasks={sessionTasks}
              menuOpenAnimation={resolveGlobalMenuOpenAnimation(
                ui.surface,
                ui.components.chat_page,
              )}
              popoverStyle={
                (ui.components.chat_page.chat_popover_style || ui.surface.popover_style) === 'crisp'
                  ? 'crisp'
                  : 'gooey'
              }
            />
          )

          return (
          <div
            ref={chatStageRef}
            data-chat-bg={ui.components.chat_page.background}
            data-chat-skin={ui.components.chat_page.background_skin || 'none'}
            data-temp-chat={isTemporaryChat ? 'true' : undefined}
            data-chat-zoom={chatZoomPercent}
            style={chatZoomPercent !== 100 ? { zoom: `${chatZoomPercent}%` } : undefined}
            className="zenko-chat-bg relative flex min-h-0 flex-1 flex-col overflow-hidden"
          >
            <AnimatePresence initial={false}>
              {!isTemporaryChat ? (
                <motion.div
                  key="standard-chat-skin"
                  initial={{ opacity: 0 }}
                  animate={{ opacity: 1 }}
                  exit={{ opacity: 0 }}
                  transition={{ duration: 0.36, ease: [0.22, 1, 0.36, 1] }}
                  className="pointer-events-none absolute inset-0 z-0"
                >
                  <ChatBackgroundSkin chatSlot={ui.components.chat_page} />
                </motion.div>
              ) : (
                <motion.div
                  key="incognito-chat-veil"
                  aria-hidden="true"
                  data-slot="temp-chat-veil"
                  initial={{ opacity: 0, scale: 1.03 }}
                  animate={{ opacity: 1, scale: 1 }}
                  exit={{ opacity: 0, scale: 0.99 }}
                  transition={{ duration: 0.42, ease: [0.22, 1, 0.36, 1] }}
                  className="pointer-events-none absolute inset-0 z-0"
                  style={{
                    background:
                      'radial-gradient(ellipse 92% 55% at 50% 0%, color-mix(in srgb, var(--accent) 14%, transparent) 0%, transparent 70%), radial-gradient(ellipse 80% 45% at 50% 100%, color-mix(in srgb, var(--accent) 8%, transparent) 0%, transparent 72%)',
                  }}
                />
              )}
            </AnimatePresence>
            <FloatingModeMenu
              isTemporary={isTemporaryChat}
              isSubagent={Boolean(activeSession?.parent_session_id)}
              permissionMode={activePolicy}
              isRunning={isRunning}
              chatSlot={ui.components.chat_page}
              planDockedInDrawer={true}
              onPromoteTemporary={activeSessionId ? () => void handlePromoteTemporaryChat() : undefined}
              onExitTemporary={() => void handleToggleTemporaryChat(false)}
              onReturnToParent={
                activeSession?.parent_session_id
                  ? () => {
                      const pid = activeSession.parent_session_id
                      if (!pid) return
                      switchToSession(pid)
                    }
                  : undefined
              }
              onApprovePlan={handleApprovePlanAction}
            />
            <ChatStream
              sessionId={activeSessionId}
              events={events}
              siblings={siblings}
              checkpoints={sessionCheckpoints}
              sessionTasks={sessionTasks}
              subagents={sessionSubagents}
              hasActiveComposerDrawer={hasActiveComposerDrawer}
              skillVersion={skillVersion}
              onSkillNotify={(message, tone) => toast(message, tone)}
              pendingApprovals={pendingApprovals}
              pendingClarifications={pendingClarifications}
              liveOrchestrator={liveOrchestrator}
              liveThinking={liveThinking}
              liveText={liveText}
              liveTools={liveTools}
              liveTimeline={liveTimeline}
              isRunning={isRunning}
              turnStartedAt={turnStartedAt}
              liveTurnError={liveTurnError}
              stoppedRun={stoppedRun}
              activeModel={activeModel}
              ui={ui}
              isTemporaryChat={isTemporaryChat}
              isSessionLoading={isSessionLoading}
              recentSessions={sessions}
              projects={projects}
              personaGreeting={personaGreeting}
              onSelectSession={(id) => switchToSession(id)}
              onNewChatInProject={(projectId) => void handleNewChatInProject(projectId)}
              setupCompleted={Boolean(config?.general?.setup_completed || hasProviderKey)}
              centeredComposer={useCenteredEmptyComposer ? promptComposerNode : undefined}
              onRewindCheckpoint={async (checkpointId, mode, overwriteManual) => {
                if (!activeSessionId) return
                try {
                  const rep = await api<RewindReport>(
                    `/api/sessions/${encodeURIComponent(activeSessionId)}/rewind`,
                    {
                      method: 'POST',
                      body: JSON.stringify({
                        checkpoint_id: checkpointId,
                        mode,
                        overwrite_manual_edits: overwriteManual,
                        summarize_abandoned: true,
                      }),
                    },
                  )
                  await loadSession(activeSessionId)
                  toast(
                    `Rewound (${rep.restored_files.length} restored, ${rep.deleted_files.length} removed${
                      rep.preserved_manual_edits.length > 0
                        ? `, ${rep.preserved_manual_edits.length} hand-edit kept`
                        : ''
                    })`,
                    'success',
                  )
                } catch (e: any) {
                  toast(e.message, 'error')
                }
              }}
              onQuickPrompt={(p) => sendMessage(p)}
              onRetryTurn={handleRetryTurnAction}
              onContinueStopped={() => {
                setStoppedRun(null)
                sendMessage('Continue from where you stopped.')
              }}
              onDiscardStopped={() => setStoppedRun(null)}
              onRegenerate={(promptText, parentId) => sendMessage(promptText, parentId)}
              onRetryTool={(toolName, argsPreview) =>
                sendMessage(
                  `Please retry tool ${toolName}${argsPreview ? ` with arguments ${argsPreview}` : ''}.`,
                )
              }
              onOpenSetup={() => setActiveView('setup')}
              onInjectPrompt={(snippet) =>
                setComposerDraft((cur) => (cur.trim() ? `${cur}\n${snippet}` : snippet))
              }
              onEditBranch={(parentId, text) => {
                void sendMessage(text, parentId)
              }}
              onSwitchBranch={async (eventId) => {
                if (!activeSessionId) return
                try {
                  await api(`/api/sessions/${encodeURIComponent(activeSessionId)}/branch`, {
                    method: 'POST',
                    body: JSON.stringify({ event_id: eventId }),
                  })
                  loadSession(activeSessionId)
                } catch (e: any) {
                  toast(e?.message || 'Failed to switch branch', 'error')
                }
              }}
              onResolveApproval={handleResolveApprovalAction}
              onResolveClarification={handleResolveClarificationAction}
            />

            {!useCenteredEmptyComposer ? (
              <div
                ref={attachComposerDockRef}
                data-slot="floating-composer-dock"
                className="pointer-events-none absolute inset-x-0 bottom-0 z-20 bg-transparent"
              >
                {promptComposerNode}
              </div>
            ) : null}

            {liveVoiceOpen ? (
              <Suspense fallback={null}>
                {(() => {
                  const lastAssistant = [...events]
                    .reverse()
                    .find(
                      (ev) =>
                        ev.role === 'assistant' &&
                        ev.kind === 'message' &&
                        typeof ev.content_json?.text === 'string' &&
                        Boolean(ev.content_json.text.trim()),
                    )
                  const latestAssistantText = isRunning
                    ? liveText
                    : (typeof lastAssistant?.content_json?.text === 'string'
                        ? lastAssistant.content_json.text
                        : '') ||
                      liveText ||
                      ''
                  const latestAssistantKey = lastAssistant?.id || (isRunning ? 'live' : '')
                  return (
                    <LiveVoiceOverlay
                      open={liveVoiceOpen}
                      onClose={() => setLiveVoiceOpen(false)}
                      isAgentRunning={isRunning}
                      latestAssistantText={latestAssistantText}
                      latestAssistantKey={latestAssistantKey}
                      onSubmitTurn={(spoken) => {
                        void sendMessage(spoken)
                      }}
                      onStopAgent={() => {
                        if (!activeSessionId) return
                        void api(`/api/sessions/${encodeURIComponent(activeSessionId)}/stop`, {
                          method: 'POST',
                        }).catch(() => {})
                      }}
                      onNotify={toast}
                    />
                  )
                })()}
              </Suspense>
            ) : null}
          </div>
          )
        })()}

        <Suspense
          fallback={
            <div className="flex flex-1 items-center justify-center text-xs text-[var(--muted)]">
              Loading view...
            </div>
          }
        >
        {activeView === 'appearance' && (
          <AppearanceStudio
            ui={ui}
            presets={presets}
            chatUiPresets={chatUiPresets}
            profiles={uiProfiles}
            globalThemeSchema={globalThemeSchema}
            studioSchema={studioSchema}
            providers={providers}
            zmodes={zmodes}
            configuredProviders={configuredProviders}
            models={activeProviderModels}
            activeProvider={activeProvider}
            activeModel={activeModel}
            initialTarget={studioJumpTarget}
            onConsumeInitialTarget={() => setStudioJumpTarget(null)}
            onPatchUi={patchUi}
            onReplaceUi={replaceUiConfig}
            onApplyChatPreset={applyChatUiPreset}
            onProfilesChanged={setUiProfiles}
            onSelectPreset={selectPreset}
            onTestToast={toast}
            onBackToChat={() => setActiveView('chat')}
          />
        )}

        {activeView === 'gateways' && (
          <GatewaysView
            toast={toast}
            tabsVariant={
              ui.surface.tabs_variant === 'segment' ||
              ui.surface.tabs_variant === 'underline' ||
              ui.surface.tabs_variant === 'skiper96'
                ? ui.surface.tabs_variant
                : 'pill'
            }
            smoothScroll={ui.motion.smooth_scroll !== false}
          />
        )}
        {activeView === 'memory' && (
          <MemoryView
            toast={toast}
            tabsVariant={
              ui.surface.tabs_variant === 'segment' ||
              ui.surface.tabs_variant === 'underline' ||
              ui.surface.tabs_variant === 'skiper96'
                ? ui.surface.tabs_variant
                : 'pill'
            }
            smoothScroll={ui.motion.smooth_scroll !== false}
          />
        )}
        {activeView === 'graph' && (
          <KnowledgeGraphView
            themeKey={`${ui.preset_id}-${ui.mode}-${ui.colors.primary}-${ui.colors.background}`}
            graphSlot={ui.components.knowledge_graph}
            toast={toast}
            onBackToChat={() => setActiveView('chat')}
          />
        )}
        {activeView === 'automation' && (
          <AutomationView
            toast={toast}
            hubDir={hubDir}
            hubCategories={hubCategories}
            ui={ui}
            tabsVariant={
              ui.surface.tabs_variant === 'segment' ||
              ui.surface.tabs_variant === 'underline' ||
              ui.surface.tabs_variant === 'skiper96'
                ? ui.surface.tabs_variant
                : 'pill'
            }
            smoothScroll={ui.motion.smooth_scroll !== false}
          />
        )}
        {activeView === 'telemetry' && (
          <DashboardView
            ui={ui}
            telemetry={telemetry}
            dailySpendLimitUsd={Number(config?.general?.daily_spend_limit_usd ?? 5)}
            logs={logs}
            jobs={jobs}
            subagents={subagents}
            subagentRoles={subagentRoles}
            taskKinds={taskKinds}
            logCategories={logCategories}
            logCounts={logCounts}
            logsDir={logsDir}
            onOpenCustomizeDashboard={() => {
              setStudioJumpTarget({ categoryId: 'workspace_views', subId: 'dashboard_charts' })
              setActiveView('appearance')
            }}
            onBackToChat={() => setActiveView('chat')}
            onKillAgent={async (agentId) => {
              try {
                await api(`/api/agents/${encodeURIComponent(agentId)}`, { method: 'DELETE' })
                const res = await api<{ agents: SubagentRecord[] }>('/api/agents')
                setSubagents(res.agents || [])
                toast('Subagent terminated', 'info')
              } catch (e: any) {
                toast(e.message, 'error')
              }
            }}
            onMergeAgent={async (agentId) => {
              try {
                const rep = await api<{ branch: string; merged: boolean }>(
                  `/api/agents/${encodeURIComponent(agentId)}/merge`,
                  { method: 'POST', body: JSON.stringify({ cleanup: true }) },
                )
                const res = await api<{ agents: SubagentRecord[] }>('/api/agents')
                setSubagents(res.agents || [])
                toast(
                  rep.merged
                    ? `Merged ${rep.branch} cleanly`
                    : `No changes to merge from ${rep.branch}`,
                  'success',
                )
              } catch (e: any) {
                toast(e.message, 'error')
              }
            }}
            onDiscardAgent={async (agentId) => {
              try {
                const rep = await api<{ branch: string }>(
                  `/api/agents/${encodeURIComponent(agentId)}/discard`,
                  { method: 'POST' },
                )
                const res = await api<{ agents: SubagentRecord[] }>('/api/agents')
                setSubagents(res.agents || [])
                toast(`Discarded worktree ${rep.branch}`, 'info')
              } catch (e: any) {
                toast(e.message, 'error')
              }
            }}
            onPruneWorktrees={async () => {
              try {
                const rep = await api<{ removed_count: number }>('/api/agents/prune', {
                  method: 'POST',
                })
                toast(`Pruned ${rep.removed_count} orphan worktree(s)`, 'info')
              } catch (e: any) {
                toast(e.message, 'error')
              }
            }}
            onMessageAgent={async (agentId, message, interrupt) => {
              try {
                const mail = await api<{ delivery_action?: string }>(
                  `/api/agents/${encodeURIComponent(agentId)}/message`,
                  {
                    method: 'POST',
                    body: JSON.stringify({ message, resume: true, interrupt }),
                  },
                )
                const res = await api<{ agents: SubagentRecord[] }>('/api/agents')
                setSubagents(res.agents || [])
                toast(`Delivered to subagent (${mail.delivery_action || 'queued'})`, 'success')
              } catch (e: any) {
                toast(e.message, 'error')
              }
            }}
            onInspectAgent={(agentId) => switchToSession(agentId)}
            onStopJob={async (jobId) => {
              try {
                await api(`/api/jobs/${encodeURIComponent(jobId)}/stop`, { method: 'POST' })
                api<BackgroundJob[]>('/api/jobs').then(setJobs).catch(() => {})
              } catch (e: any) {
                toast(e.message, 'error')
              }
            }}
            onRestartJob={async (jobId) => {
              try {
                await api(`/api/jobs/${encodeURIComponent(jobId)}/restart`, { method: 'POST' })
                api<BackgroundJob[]>('/api/jobs').then(setJobs).catch(() => {})
                toast('Task restarted', 'success')
              } catch (e: any) {
                toast(e.message, 'error')
              }
            }}
            onDeleteJob={async (jobId) => {
              try {
                await api(`/api/jobs/${encodeURIComponent(jobId)}`, { method: 'DELETE' })
                setJobs((prev) => prev.filter((j) => j.id !== jobId))
              } catch (e: any) {
                toast(e.message, 'error')
              }
            }}
            onPruneJobs={async (kind) => {
              try {
                const res = await api<{ pruned: number }>('/api/jobs/prune', {
                  method: 'POST',
                  body: JSON.stringify({ kind: kind === 'all' ? null : kind }),
                })
                api<BackgroundJob[]>('/api/jobs').then(setJobs).catch(() => {})
                toast(`Pruned ${res.pruned} finished task(s)`, 'info')
              } catch (e: any) {
                toast(e.message, 'error')
              }
            }}
            onQueryLogs={async (params) => {
              const qs = new URLSearchParams()
              if (params.category && params.category !== 'all') qs.set('category', params.category)
              if (params.level && params.level !== 'all') qs.set('level', params.level)
              if (params.sessionId) qs.set('session_id', params.sessionId)
              if (params.search) qs.set('search', params.search)
              qs.set('limit', '200')
              try {
                const rows = await api<LogEntry[]>(`/api/logs?${qs.toString()}`)
                setLogs(rows)
              } catch {
                /* keep existing buffer on transient error */
              }
            }}
            onRefresh={() => {
              api<DaemonTelemetry>('/api/telemetry').then(setTelemetry).catch(() => {})
              api<LogEntry[]>('/api/logs?limit=200').then(setLogs).catch(() => {})
              api<BackgroundJob[]>('/api/jobs').then(setJobs).catch(() => {})
              api<{ agents: SubagentRecord[] }>('/api/agents')
                .then((res) => setSubagents(res.agents || []))
                .catch(() => {})
            }}
          />
        )}
        {activeView === 'setup' && (
          <SetupView
            ui={ui}
            settingsSchema={settingsSchema}
            executionPolicyOptions={executionPolicyOptions}
            browserEngineOptions={browserEngineOptions}
            browserLaunchModeOptions={browserLaunchModeOptions}
            config={config}
            providers={providers}
            cliAgents={cliAgents}
            openaiCodexOAuth={openaiCodexOAuth}
            configuredProviders={configuredProviders}
            providerKeyPreviews={providerKeyPreviews}
            zmodes={zmodes}
            zmode={activeZMode}
            zmodeCustomized={zmodeCustomized}
            onSelectZMode={applyZMode}
            onZModeCustomizedChange={setZModeCustomized}
            conciseModes={conciseModes}
            conciseMode={activeConciseMode}
            autoClarityEnabled={autoClarityEnabled}
            readLessEnabled={readLessEnabled}
            streamingEnabled={streamingEnabled}
            onToggleStreaming={handleToggleStreaming}
            onUpdateConcise={updateConciseSettings}
            onCustomizeConciseButton={() => {
              setStudioJumpTarget({ categoryId: 'chat_input', subId: 'concise_button' })
              setActiveView('appearance')
            }}
            onOpenAppearance={(target) => {
              if (target) setStudioJumpTarget(target)
              setActiveView('appearance')
            }}
            onBackToChat={() => setActiveView('chat')}
            onToggleMode={() =>
              selectPreset(ui.preset_id || 'zenko_vermilion', ui.mode === 'light' ? 'dark' : 'light')
            }
            hasTelegram={hasTelegram}
            webSearchProviders={webSearchProviders}
            hasBraveSearchKey={hasBraveSearchKey}
            hasTavilySearchKey={hasTavilySearchKey}
            mcpServers={mcpServers}
            lspRegistry={lspRegistry}
            lspActive={lspActive}
            onMcpUpdated={setMcpServers}
            onLspUpdated={setLspActive}
            onSaved={() => {
              bootstrap()
              setActiveView('chat')
            }}
            onRefreshBootstrap={() => {
              bootstrap()
            }}
            onNotificationsUpdated={(next) => {
              notificationsRef.current = next
              setConfig((prev: any) => (prev ? { ...prev, notifications: next } : prev))
            }}
            initialPageId={settingsJumpPageId}
            tabsVariant={
              ui.surface.tabs_variant === 'segment' ||
              ui.surface.tabs_variant === 'underline' ||
              ui.surface.tabs_variant === 'skiper96'
                ? ui.surface.tabs_variant
                : 'pill'
            }
            smoothScroll={ui.motion.smooth_scroll !== false}
            toast={toast}
          />
        )}
        </Suspense>
      </GpuGlideMain>

      {/* Global Right Multi-Tab Live Preview Sidebar (Documents, Sheets, Markdown, Code, Images & Websites) */}
      <GlobalPreviewHost hidden={activeView === 'appearance' || activeView === 'setup'} />

      {/* Right Generative Widgets Sidebar — lazy-loaded on first open, then animated smoothly */}
      {rightWidgetsMounted || rightWidgetsOpen ? (
        <Suspense fallback={null}>
          <RightWidgetSidebar
            open={rightWidgetsOpen}
            hidden={activeView === 'appearance' || activeView === 'setup'}
            ui={ui}
            activeView={activeView}
            onSelectView={setActiveView}
            onCloseToDock={() => setRightWidgetsOpen(false)}
            onToggleMode={() =>
              selectPreset(ui.preset_id || 'zenko_vermilion', ui.mode === 'light' ? 'dark' : 'light')
            }
            onOpenQuickSearch={() => setCmdKOpen(true)}
            isTemporaryChat={isTemporaryChat}
            onToggleTemporaryChat={() => {
              setActiveView('chat')
              void handleToggleTemporaryChat(!isTemporaryChat)
            }}
            monitorOpen={monitorOpen}
            activeBgCount={activeBgCount}
            onToggleMonitor={() => setMonitorOpen((o) => !o)}
            onAskAgentCreateWidget={(prompt) => {
              setActiveView('chat')
              void sendMessage(prompt)
            }}
            onNotify={(msg, tone) => toast(msg, tone)}
          />
        </Suspense>
      ) : null}

      {/* Signature Floating Right Vertical Icon Dock — glides smoothly away inside Studios, Preview Sidebar, or Right Widgets Sidebar */}
      <GlobalFloatingDockGuard
        hidden={activeView === 'appearance' || activeView === 'setup'}
        widgetsOpen={rightWidgetsOpen}
      >
        <FloatingDock
          activeView={activeView}
          onSelectView={setActiveView}
          ui={ui}
          onToggleMode={() =>
            selectPreset(ui.preset_id || 'zenko_vermilion', ui.mode === 'light' ? 'dark' : 'light')
          }
          onOpenQuickCustomizer={() => setQuickCustomizerOpen((o) => !o)}
          onOpenQuickSearch={() => setCmdKOpen(true)}
          isTemporaryChat={isTemporaryChat}
          onToggleTemporaryChat={() => {
            setActiveView('chat')
            void handleToggleTemporaryChat(!isTemporaryChat)
          }}
          monitorOpen={monitorOpen}
          activeBgCount={activeBgCount}
          onToggleMonitor={() => setMonitorOpen((o) => !o)}
          streamingEnabled={streamingEnabled}
          onToggleStreaming={handleToggleStreaming}
          permissionMode={activePolicy}
          onChangePermission={handleChangePermission}
          zmodes={zmodes}
          zmode={activeZMode}
          onSelectZMode={applyZMode}
          onToggleCollapse={() => {
            setRightWidgetsMounted(true)
            setRightWidgetsOpen(true)
          }}
        />
      </GlobalFloatingDockGuard>

      {/* Compact Draggable, Hideable Live Terminal & Background Tasks Monitor (lazy-loaded on open) */}
      {monitorOpen && activeView !== 'appearance' && activeView !== 'setup' && (
        <Suspense fallback={null}>
        <FloatingActivityMonitor
          open={monitorOpen}
          onClose={() => setMonitorOpen(false)}
          jobs={jobs}
          subagents={subagents}
          terminalBuffers={terminalBuffers}
          onHydrateBuffer={(jobId, content) =>
            setTerminalBuffers((prev) => ({ ...prev, [jobId]: content }))
          }
          activeSessionId={activeSessionId}
          isSessionRunning={isRunning}
          popoverStyle={ui.surface.popover_style === 'crisp' ? 'crisp' : 'gooey'}
          tabsVariant={
            ui.surface.tabs_variant === 'segment' ||
            ui.surface.tabs_variant === 'underline' ||
            ui.surface.tabs_variant === 'skiper96'
              ? ui.surface.tabs_variant
              : 'pill'
          }
          onStopJob={async (jobId) => {
            try {
              await api(`/api/jobs/${encodeURIComponent(jobId)}/stop`, { method: 'POST' })
              toast('Task stopped', 'info')
            } catch (e: any) {
              toast(e.message, 'error')
            }
          }}
          onClearJobOutput={async (jobId) => {
            try {
              await api(`/api/jobs/${encodeURIComponent(jobId)}/clear`, { method: 'POST' })
              setTerminalBuffers((prev) => ({ ...prev, [jobId]: '' }))
              setJobs((prev) =>
                prev.map((j) => (j.id === jobId ? { ...j, bytes_written: 0 } : j)),
              )
              toast('Task log cleared', 'info')
            } catch (e: any) {
              toast(e.message, 'error')
            }
          }}
          onDeleteJob={async (jobId) => {
            try {
              await api(`/api/jobs/${encodeURIComponent(jobId)}`, { method: 'DELETE' })
              setJobs((prev) => prev.filter((j) => j.id !== jobId))
              setTerminalBuffers((prev) => {
                const next = { ...prev }
                delete next[jobId]
                return next
              })
            } catch (e: any) {
              toast(e.message, 'error')
            }
          }}
          onClearDoneJobs={async () => {
            try {
              const res = await api<{ pruned: number }>('/api/jobs/prune', {
                method: 'POST',
                body: JSON.stringify({ kind: null }),
              })
              const refreshed = await api<BackgroundJob[]>('/api/jobs').catch(() => [])
              setJobs(refreshed)
              setTerminalBuffers({})
              toast(
                res.pruned > 0
                  ? `Cleared ${res.pruned} finished task log(s)`
                  : 'Cleared zenko_task buffers',
                'info',
              )
            } catch (e: any) {
              toast(e.message, 'error')
            }
          }}
          onSendJobInput={async (jobId, input) => {
            try {
              await api(`/api/jobs/${encodeURIComponent(jobId)}/input`, {
                method: 'POST',
                body: JSON.stringify({ input }),
              })
            } catch (e: any) {
              toast(e.message, 'error')
            }
          }}
          onDemoteForeground={async () => {
            if (!activeSessionId) return
            try {
              const res = await api<{ demoted: boolean }>(
                `/api/sessions/${encodeURIComponent(activeSessionId)}/background`,
                { method: 'POST' },
              )
              toast(
                res.demoted
                  ? 'Handed off command to async background job'
                  : 'Command is already running in background',
                'info',
              )
            } catch (e: any) {
              toast(e.message, 'error')
            }
          }}
          onKillAgent={async (agentId) => {
            try {
              await api(`/api/agents/${encodeURIComponent(agentId)}`, { method: 'DELETE' })
              const res = await api<{ agents: SubagentRecord[] }>('/api/agents')
              setSubagents(res.agents || [])
              toast('Subagent terminated', 'info')
            } catch (e: any) {
              toast(e.message, 'error')
            }
          }}
          onInspectAgent={(agentId) => switchToSession(agentId)}
        />
        </Suspense>
      )}

      {/* Slide-Over Quick Customizer Sheet (Cmd/Ctrl + .) */}
      <AnimatePresence>
        {quickCustomizerOpen && (
          <div
            className="fixed inset-x-0 bottom-0 top-[var(--zenko-topbar-offset,0px)] z-50 flex justify-end bg-[color-mix(in_srgb,var(--bg)_62%,transparent)] backdrop-blur-xs"
            onClick={(e) => e.target === e.currentTarget && setQuickCustomizerOpen(false)}
          >
            <motion.div
              initial={{ x: 380 }}
              animate={{ x: 0 }}
              exit={{ x: 380 }}
              transition={SPRING_PANEL}
              className="flex h-full w-full max-w-[380px] flex-col border-l border-[var(--border)] bg-[var(--surface)]"
            >
              <CompactScrollArea className="min-h-0 flex-1" viewportClassName="p-5 pr-6">
                <div className="flex flex-col gap-5">
                  <div className="flex items-center justify-between">
                    <strong className="text-[15px]">Quick Customize</strong>
                    <div className="flex items-center gap-2">
                      <ThemeToggle
                        mode={ui.mode === 'light' ? 'light' : 'dark'}
                        variant={ui.motion.theme_transition || 'circle-blur'}
                        start="top-right"
                        onToggle={() =>
                          selectPreset(ui.preset_id || 'zenko_vermilion', ui.mode === 'light' ? 'dark' : 'light')
                        }
                        className="h-7 w-7 rounded-lg border border-[var(--border)] bg-[var(--bg)] text-[var(--fg)] hover:border-[var(--accent)]/50"
                        iconClassName="size-3.5"
                      />
                      <button
                        type="button"
                        onClick={() => setQuickCustomizerOpen(false)}
                        className="cursor-pointer text-[var(--muted)] hover:text-[var(--fg)]"
                      >
                        <X size={16} />
                      </button>
                    </div>
                  </div>

                  {/* Prebuilt Chat UI Style Presets */}
                  {chatUiPresets.length > 0 && (
                    <div className="flex flex-col gap-2">
                      <span className="font-mono text-[10.5px] uppercase tracking-wider text-[var(--muted)]">
                        Chat UI Style
                      </span>
                      <div className="grid grid-cols-2 gap-1.5">
                        {chatUiPresets.map((preset) => {
                          const isActive = ui.components.chat_page.chat_style_preset === preset.id
                          return (
                            <button
                              key={preset.id}
                              type="button"
                              onClick={() => applyChatUiPreset(preset)}
                              className={cn(
                                'flex cursor-pointer flex-col gap-0.5 rounded-lg border px-2.5 py-2 text-left transition-colors',
                                isActive
                                  ? 'border-[var(--accent)] bg-[color-mix(in_srgb,var(--accent)_10%,var(--card))]'
                                  : 'border-[var(--border)] bg-[var(--card)]/70 hover:border-[var(--fg)]/25',
                              )}
                            >
                              <span className="truncate text-[12px] font-medium text-[var(--fg)]">
                                {preset.label}
                              </span>
                              <span className="line-clamp-1 text-[10px] text-[var(--muted)]">
                                {preset.tagline}
                              </span>
                            </button>
                          )
                        })}
                      </div>
                    </div>
                  )}

                  {/* Quick Agent Activity Mode */}
                  <div className="flex flex-col gap-2">
                    <span className="font-mono text-[10.5px] uppercase tracking-wider text-[var(--muted)]">
                      Agent Working Mode
                    </span>
                    <div className="grid grid-cols-1 gap-1.5">
                      {(
                        [
                          ['interleaved', 'Interleaved Trace (Thoughts + Tools)'],
                          ['calm_status', 'Calm Live Status (Writing 3s)'],
                          ['vertical_stream', 'Vertical Stream (Think → Tools → Output)'],
                        ] as const
                      ).map(([modeId, modeLabel]) => {
                        const active = (ui.components.chat_page.chatcn_mode || 'interleaved') === modeId
                        return (
                          <button
                            key={modeId}
                            type="button"
                            onClick={() =>
                              patchUi((d) => {
                                d.components.chat_page.chatcn_mode = modeId
                              })
                            }
                            className={cn(
                              'cursor-pointer rounded-lg border px-2.5 py-1.5 text-left text-[11.5px] font-medium transition-colors',
                              active
                                ? 'border-[var(--accent)] bg-[color-mix(in_srgb,var(--accent)_10%,var(--card))] text-[var(--fg)]'
                                : 'border-[var(--border)] bg-[var(--card)]/60 text-[var(--muted)] hover:text-[var(--fg)]',
                            )}
                          >
                            {modeLabel}
                          </button>
                        )
                      })}
                    </div>
                  </div>

                  {/* Quick Total App & Chat Page Zoom */}
                  <div className="flex flex-col gap-2">
                    <div className="flex items-center justify-between">
                      <span className="font-mono text-[10px] uppercase tracking-wider text-[var(--muted)]">
                        Total App Zoom
                      </span>
                      <span className="font-mono text-[10.5px] text-[var(--accent)]">
                        {clampAppZoom(ui.layout?.app_zoom_percent)}%
                      </span>
                    </div>
                    <div className="flex rounded-lg border border-[var(--border)] bg-[var(--bg)] p-0.5">
                      {DESKTOP_ZOOM_PRESETS.map((pct) => (
                        <button
                          key={pct}
                          type="button"
                          onClick={() =>
                            patchUi((d) => {
                              d.layout.app_zoom_percent = pct
                            })
                          }
                          className={cn(
                            'flex-1 cursor-pointer rounded-md py-1 font-mono text-[10px] transition-colors',
                            clampAppZoom(ui.layout?.app_zoom_percent) === pct
                              ? 'bg-[var(--card)] font-medium text-[var(--accent)]'
                              : 'text-[var(--muted)] hover:text-[var(--fg)]',
                          )}
                        >
                          {pct}%
                        </button>
                      ))}
                    </div>
                    <div className="flex items-center justify-between pt-0.5">
                      <span className="font-mono text-[10px] uppercase tracking-wider text-[var(--muted)]">
                        Chat Page Zoom
                      </span>
                      <span className="font-mono text-[10.5px] text-[var(--accent)]">
                        {chatZoomPercent}%
                      </span>
                    </div>
                    <div className="flex rounded-lg border border-[var(--border)] bg-[var(--bg)] p-0.5">
                      {DESKTOP_ZOOM_PRESETS.map((pct) => (
                        <button
                          key={pct}
                          type="button"
                          onClick={() =>
                            patchUi((d) => {
                              d.layout.chat_zoom_percent = pct
                            })
                          }
                          className={cn(
                            'flex-1 cursor-pointer rounded-md py-1 font-mono text-[10px] transition-colors',
                            chatZoomPercent === pct
                              ? 'bg-[var(--card)] font-medium text-[var(--accent)]'
                              : 'text-[var(--muted)] hover:text-[var(--fg)]',
                          )}
                        >
                          {pct}%
                        </button>
                      ))}
                    </div>
                  </div>

                  {/* Quick Reading Width & Density */}
                  <div className="grid grid-cols-2 gap-3">
                    <div className="flex flex-col gap-1.5">
                      <span className="font-mono text-[10px] uppercase tracking-wider text-[var(--muted)]">
                        Width
                      </span>
                      <div className="flex rounded-lg border border-[var(--border)] bg-[var(--bg)] p-0.5">
                        {(['narrow', 'balanced', 'wide'] as const).map((w) => (
                          <button
                            key={w}
                            type="button"
                            onClick={() =>
                              patchUi((d) => {
                                d.components.chat_page.content_width = w
                              })
                            }
                            className={cn(
                              'flex-1 cursor-pointer rounded-md py-1 text-[10.5px] capitalize transition-colors',
                              ui.components.chat_page.content_width === w
                                ? 'bg-[var(--card)] font-medium text-[var(--accent)]'
                                : 'text-[var(--muted)] hover:text-[var(--fg)]',
                            )}
                          >
                            {w}
                          </button>
                        ))}
                      </div>
                    </div>
                    <div className="flex flex-col gap-1.5">
                      <span className="font-mono text-[10px] uppercase tracking-wider text-[var(--muted)]">
                        Density
                      </span>
                      <div className="flex rounded-lg border border-[var(--border)] bg-[var(--bg)] p-0.5">
                        {(['compact', 'balanced', 'spacious'] as const).map((den) => (
                          <button
                            key={den}
                            type="button"
                            onClick={() =>
                              patchUi((d) => {
                                d.layout.density = den
                              })
                            }
                            className={cn(
                              'flex-1 cursor-pointer rounded-md py-1 text-[10.5px] capitalize transition-colors',
                              ui.layout.density === den
                                ? 'bg-[var(--card)] font-medium text-[var(--accent)]'
                                : 'text-[var(--muted)] hover:text-[var(--fg)]',
                            )}
                          >
                            {den.slice(0, 4)}
                          </button>
                        ))}
                      </div>
                    </div>
                  </div>

                  <div className="flex flex-col gap-2">
                    <span className="font-mono text-[10.5px] uppercase tracking-wider text-[var(--muted)]">
                      Global Color Themes
                    </span>
                    <Suspense fallback={null}>
                      <ThemeSelector
                        className="grid-cols-2 sm:grid-cols-2 lg:grid-cols-2"
                        value={ui.preset_id}
                        mode={ui.mode === 'light' ? 'light' : 'dark'}
                        onChange={selectPreset}
                        themes={presets}
                      />
                    </Suspense>
                  </div>
                  <button
                    type="button"
                    onClick={() => {
                      setQuickCustomizerOpen(false)
                      setActiveView('appearance')
                    }}
                    className="z-btn z-btn-primary w-full"
                  >
                    Open Full Customization Studio →
                  </button>
                </div>
              </CompactScrollArea>
            </motion.div>
          </div>
        )}
      </AnimatePresence>

      {/* Global Fuzzy Quick Search (lazy-loaded on Cmd/Ctrl+K or Search button) */}
      {cmdKOpen ? (
        <Suspense fallback={null}>
        <GlobalQuickSearch
        open={cmdKOpen}
        onClose={() => setCmdKOpen(false)}
        sessions={sessions}
        projects={projects}
        settingsSchema={settingsSchema}
        studioSchema={studioSchema}
        isDarkMode={ui.mode !== 'light'}
        streamingEnabled={streamingEnabled}
        isTemporaryChat={isTemporaryChat}
        onSelectChat={(id) => switchToSession(id)}
        onNewChat={() => switchToSession(null)}
        onNewChatInProject={(pid) => void handleNewChatInProject(pid)}
        onToggleTemporaryChat={() => void handleToggleTemporaryChat(!isTemporaryChat)}
        onSelectView={(view) => setActiveView(view)}
        onOpenSettingsPage={(pageId) => {
          setSettingsJumpPageId(pageId)
          setActiveView('setup')
        }}
        onOpenStudioTarget={(categoryId, subId) => {
          setStudioJumpTarget({ categoryId, subId })
          setActiveView('appearance')
        }}
        onToggleMode={() =>
          selectPreset(ui.preset_id || 'zenko_vermilion', ui.mode === 'light' ? 'dark' : 'light')
        }
        onToggleStreaming={() => void handleToggleStreaming()}
        onToggleMonitor={() => setMonitorOpen((o) => !o)}
        paletteStyle={ui.surface.command_palette_style || 'default'}
        className={resolveComponentChrome(ui.components.chat_page, 'command_palette')}
      />
        </Suspense>
      ) : null}

      {/* Clear Active Chat Confirmation Modal via BeUI CenterMorphModal */}
      <CenterMorphModal open={clearConfirmOpen} onOpenChange={setClearConfirmOpen}>
        <CenterMorphModalContent
          ariaLabel="Clear Active Chat"
          modalStyle={ui.surface.modal_style || 'center_morph'}
          className={cn('max-w-[400px] p-6', resolveComponentChrome(ui.components.chat_page, 'modal'))}
        >
          <h3 className="text-[16px] font-semibold text-[var(--fg)]">Clear active chat?</h3>
          <p className="mt-2 text-[13px] leading-relaxed text-[var(--muted)]">
            This clears messages from the current conversation view while keeping your workspace files and saved memory intact.
          </p>
          <div className="mt-5 flex items-center justify-end gap-2">
            <CenterMorphModalClose>
              <button type="button" className="z-btn z-btn-secondary z-btn-sm">
                Cancel
              </button>
            </CenterMorphModalClose>
            <button
              type="button"
              onClick={async () => {
                setClearConfirmOpen(false)
                if (!activeSessionId) return
                try {
                  await api(`/api/sessions/${encodeURIComponent(activeSessionId)}/clear`, { method: 'POST' })
                  invalidateCachedSession(activeSessionId)
                  setEvents([])
                  setLiveText('')
                  setLiveThinking('')
                  setLiveTools([])
                  toast('Chat cleared', 'success')
                } catch (e: any) {
                  toast(e?.message || 'Failed to clear chat', 'error')
                }
              }}
              className="z-btn z-btn-danger z-btn-sm"
            >
              Clear Chat
            </button>
          </div>
        </CenterMorphModalContent>
      </CenterMorphModal>

      {/* Toast Stack powered by SpectrumUI, BeUI AnimatedToastStack, EaseUI Swipe Toaster, or customizable Zenko Toasts */}
      {(() => {
        const toastPos = ui.surface.toast_position || 'bottom_right'
        const toastStyle = ui.surface.toast_style || 'beui_toast_stack'
        const toastChrome = resolveComponentChrome(ui.components.chat_page, 'toast')
        const posClass =
          TOAST_POSITION_STACK_CLASS[toastPos] || TOAST_POSITION_STACK_CLASS.bottom_right
        const beuiPos = TOAST_POSITION_TO_BEUI[toastPos] || 'bottom-right'

        if (toastStyle === 'spectrum_toast_stack') {
          return toasts.length > 0 ? (
            <div
              data-slot="zenko-toast-viewport"
              data-toast-style="spectrum_toast_stack"
              data-toast-position={toastPos}
              className={cn(
                'pointer-events-none fixed z-[550] flex w-[min(22rem,calc(100vw-2.5rem))] flex-col',
                posClass,
              )}
            >
              <div className="pointer-events-auto w-full">
                <SpectrumToastStack
                  toasts={toasts.map((t) => ({
                    id: String(t.id),
                    title: t.message,
                    kind: t.kind,
                  }))}
                  onDismiss={(id) =>
                    setToasts((prev) => prev.filter((item) => String(item.id) !== id))
                  }
                  className={toastChrome}
                />
              </div>
            </div>
          ) : null
        }

        if (toastStyle === 'beui_toast_stack') {
          return (
            <BeuiAnimatedToastStack
              fixed
              position={beuiPos}
              toasts={toasts.map((t) => ({
                id: String(t.id),
                title: t.message,
                status: t.kind === 'error' ? 'error' : t.kind === 'success' ? 'success' : 'info',
              }))}
              onDismiss={(id) =>
                setToasts((prev) => prev.filter((item) => String(item.id) !== id))
              }
              classNames={toastChrome ? { surface: toastChrome } : undefined}
            />
          )
        }

        if (toastStyle === 'easeui_toast') {
          return <EaseToaster position={toastPos} />
        }

        const isTop = toastPos.startsWith('top_')
        const yOffset = isTop ? -10 : 10
        return (
          <div
            data-slot="zenko-toast-viewport"
            data-toast-style={toastStyle}
            data-toast-position={toastPos}
            className={cn(
              'pointer-events-none fixed z-[550] flex w-[min(23rem,calc(100vw-2.5rem))] flex-col gap-2',
              posClass,
            )}
          >
              <AnimatePresence>
                {toasts.map((t) => {
                  const accentColor =
                    t.kind === 'error'
                      ? 'var(--destructive)'
                      : t.kind === 'success'
                        ? 'var(--success)'
                        : 'var(--accent)'

                  if (toastStyle === 'shadcn_toast') {
                    return (
                      <motion.div
                        key={t.id}
                        initial={{ opacity: 0, y: yOffset, scale: 0.97 }}
                        animate={{ opacity: 1, y: 0, scale: 1 }}
                        exit={{ opacity: 0, y: yOffset, scale: 0.97 }}
                        className="pointer-events-auto flex w-full items-start justify-between gap-3 rounded-[var(--radius)] border border-[var(--border)] bg-[var(--card)] p-3.5 text-[var(--fg)] shadow-lg"
                      >
                        <div className="min-w-0 flex-1">
                          <div className="text-[12.5px] font-semibold tracking-tight text-[var(--fg)]">
                            {t.kind === 'error'
                              ? 'Action failed'
                              : t.kind === 'success'
                                ? 'Saved'
                                : 'Notification'}
                          </div>
                          <div className="mt-0.5 text-[12px] text-[var(--muted)]">{t.message}</div>
                        </div>
                        <button
                          type="button"
                          onClick={() => setToasts((prev) => prev.filter((item) => item.id !== t.id))}
                          className="shrink-0 cursor-pointer rounded-md border border-[var(--border)] bg-[var(--surface)] px-2 py-0.5 text-[11px] font-medium text-[var(--fg)] hover:border-[var(--accent)]"
                        >
                          Dismiss
                        </button>
                      </motion.div>
                    )
                  }

                  if (toastStyle === 'chatcn_agent_notification') {
                    return (
                      <div key={t.id} className="pointer-events-auto">
                        <ChatCnAgentNotification
                          title={t.message}
                          tone={t.kind}
                          onDismiss={() => setToasts((prev) => prev.filter((item) => item.id !== t.id))}
                        />
                      </div>
                    )
                  }

                  if (toastStyle === 'uistacks_memory_toast') {
                    return (
                      <div key={t.id} className="pointer-events-auto">
                        <UiStacksMemoryToast
                          message={t.message}
                          tone={t.kind}
                          onDismiss={() => setToasts((prev) => prev.filter((item) => item.id !== t.id))}
                        />
                      </div>
                    )
                  }

                  if (toastStyle === 'minimal_pill') {
                    return (
                      <motion.div
                        key={t.id}
                        initial={{ opacity: 0, y: yOffset, scale: 0.96 }}
                        animate={{ opacity: 1, y: 0, scale: 1 }}
                        exit={{ opacity: 0, y: yOffset, scale: 0.96 }}
                        className="pointer-events-auto inline-flex max-w-full items-center gap-2 rounded-full border border-[var(--border)] bg-[var(--surface)]/95 px-4 py-2 text-[12.5px] text-[var(--fg)] shadow-xl backdrop-blur-md"
                      >
                        <span
                          aria-hidden="true"
                          className="h-2 w-2 shrink-0 rounded-full"
                          style={{ backgroundColor: accentColor }}
                        />
                        <span className="truncate">{t.message}</span>
                      </motion.div>
                    )
                  }

                  if (toastStyle === 'accent_bar') {
                    return (
                      <motion.div
                        key={t.id}
                        initial={{ opacity: 0, y: yOffset }}
                        animate={{ opacity: 1, y: 0 }}
                        exit={{ opacity: 0, y: yOffset }}
                        className="pointer-events-auto w-full rounded-[var(--radius)] border border-[var(--border)] border-l-[3px] bg-[var(--surface)]/96 px-3.5 py-2.5 text-[12.5px] text-[var(--fg)] shadow-xl backdrop-blur-md"
                        style={{ borderLeftColor: accentColor }}
                      >
                        {t.message}
                      </motion.div>
                    )
                  }

                  if (toastStyle === 'glass_toast') {
                    return (
                      <motion.div
                        key={t.id}
                        initial={{ opacity: 0, y: yOffset, scale: 0.97 }}
                        animate={{ opacity: 1, y: 0, scale: 1 }}
                        exit={{ opacity: 0, y: yOffset, scale: 0.97 }}
                        className="pointer-events-auto flex w-full items-center gap-2.5 rounded-[var(--radius-lg)] border bg-[var(--surface)]/70 px-4 py-2.5 text-[12.5px] text-[var(--fg)] shadow-[0_14px_36px_rgba(0,0,0,0.34)] backdrop-blur-xl"
                        style={{
                          borderColor: `color-mix(in srgb, ${accentColor} 38%, var(--border))`,
                        }}
                      >
                        <span
                          aria-hidden="true"
                          className="h-2 w-2 shrink-0 rounded-full"
                          style={{ backgroundColor: accentColor }}
                        />
                        <span className="min-w-0 flex-1">{t.message}</span>
                      </motion.div>
                    )
                  }

                  if (toastStyle === 'tweenly_notification_feed') {
                    return (
                      <div key={t.id} className="pointer-events-auto w-full">
                        <TweenlyNotificationFeedItem
                          tone={t.kind}
                          title={t.message}
                          onDismiss={() =>
                            setToasts((prev) => prev.filter((item) => item.id !== t.id))
                          }
                          className={resolveComponentChrome(ui.components.chat_page, 'toast')}
                        />
                      </div>
                    )
                  }

                  if (toastStyle === 'kryptonite_toast') {
                    return (
                      <div key={t.id} className="pointer-events-auto w-full">
                        <KryptoniteToast
                          tone={
                            t.kind === 'error'
                              ? 'destructive'
                              : t.kind === 'success'
                                ? 'success'
                                : 'info'
                          }
                          title={t.message}
                          onDismiss={() =>
                            setToasts((prev) => prev.filter((item) => item.id !== t.id))
                          }
                          className={resolveComponentChrome(ui.components.chat_page, 'toast')}
                        />
                      </div>
                    )
                  }

                  if (toastStyle === 'rareui_toast') {
                    return (
                      <div key={t.id} className="pointer-events-auto w-full">
                        <RareUiToast
                          tone={
                            t.kind === 'error'
                              ? 'destructive'
                              : t.kind === 'success'
                                ? 'success'
                                : 'info'
                          }
                          title={t.message}
                          onDismiss={() =>
                            setToasts((prev) => prev.filter((item) => item.id !== t.id))
                          }
                          className={resolveComponentChrome(ui.components.chat_page, 'toast')}
                        />
                      </div>
                    )
                  }

                  if (ui.surface.alert_style === 'kryptonite_alert') {
                    return (
                      <div key={t.id} className="pointer-events-auto w-full">
                        <KryptoniteAlert
                          tone={
                            t.kind === 'error'
                              ? 'destructive'
                              : t.kind === 'success'
                                ? 'success'
                                : 'info'
                          }
                          title={t.message}
                          onDismiss={() =>
                            setToasts((prev) => prev.filter((item) => item.id !== t.id))
                          }
                          className={resolveComponentChrome(ui.components.chat_page, 'alert')}
                        />
                      </div>
                    )
                  }

                  if (ui.surface.alert_style === 'knowns_alert') {
                    return (
                      <div key={t.id} className="pointer-events-auto w-full">
                        <KnownsAlert
                          variant={
                            t.kind === 'error'
                              ? 'danger'
                              : t.kind === 'success'
                                ? 'success'
                                : 'info'
                          }
                          title={t.message}
                          onDismiss={() =>
                            setToasts((prev) => prev.filter((item) => item.id !== t.id))
                          }
                          className={resolveComponentChrome(ui.components.chat_page, 'alert')}
                        />
                      </div>
                    )
                  }

                  if (ui.surface.alert_style === 'chatcn_system_notice') {
                    return (
                      <div key={t.id} className="pointer-events-auto w-full">
                        <ChatCnSystemNotice
                          message={t.message}
                          tone={t.kind === 'error' ? 'warning' : t.kind === 'success' ? 'accent' : 'info'}
                          onDismiss={() => setToasts((prev) => prev.filter((item) => item.id !== t.id))}
                        />
                      </div>
                    )
                  }

                  if (ui.surface.alert_style === 'easeui_alert') {
                    return (
                      <EaseAlert
                        key={t.id}
                        variant={
                          t.kind === 'error'
                            ? 'destructive'
                            : t.kind === 'success'
                              ? 'success'
                              : 'neutral'
                        }
                        className="pointer-events-auto w-full bg-[var(--surface)]/95 px-3.5 py-2.5 text-[12.5px] shadow-xl backdrop-blur-md"
                      >
                        <EaseAlertDescription className="mt-0 text-[12.5px] text-[var(--fg)]">
                          {t.message}
                        </EaseAlertDescription>
                      </EaseAlert>
                    )
                  }

                  if (ui.surface.alert_style !== 'compact') {
                    return (
                      <Alert
                        key={t.id}
                        variant={
                          t.kind === 'error'
                            ? 'destructive'
                            : t.kind === 'success'
                              ? 'success'
                              : 'info'
                        }
                        className="pointer-events-auto w-full bg-[var(--surface)]/95 px-3.5 py-2.5 text-[12.5px] shadow-xl backdrop-blur-md"
                      >
                        <AlertIcon />
                        <AlertContent>
                          <AlertDescription className="text-[12.5px] text-[var(--fg)]">
                            {t.message}
                          </AlertDescription>
                        </AlertContent>
                      </Alert>
                    )
                  }

                  return (
                    <motion.div
                      key={t.id}
                      initial={{ opacity: 0, y: yOffset }}
                      animate={{ opacity: 1, y: 0 }}
                      exit={{ opacity: 0, y: yOffset }}
                      className="pointer-events-auto w-full rounded-xl border bg-[var(--surface)] px-3.5 py-2 text-[12.5px] shadow-xl"
                      style={{
                        borderColor:
                          t.kind === 'error'
                            ? 'var(--destructive)'
                            : t.kind === 'success'
                              ? 'color-mix(in srgb, var(--accent) 52%, var(--border))'
                              : 'var(--border)',
                      }}
                    >
                      {t.message}
                    </motion.div>
                  )
                })}
              </AnimatePresence>
            </div>
          )
      })()}
    </div>
    </div>
    </GlobalPreviewProvider>
    </ZenkoTooltipProvider>
    </ZenkoIconProvider>
  )
}
