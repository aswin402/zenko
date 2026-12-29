export type PermissionMode = 'plan' | 'strict' | 'balanced' | 'autonomous'
export type SessionStatus = 'idle' | 'running' | 'waiting_approval' | 'paused' | 'error'

export interface ChatProject {
  id: string
  name: string
  icon: string
  description: string
  sort_order: number
  created_at: string
  updated_at: string
}

export interface Session {
  id: string
  title: string
  channel: string
  external_chat_id?: string | null
  external_thread_id?: string | null
  workspace_dir?: string | null
  parent_session_id?: string | null
  agent_role?: string | null
  agent_depth?: number
  worktree_branch?: string | null
  project_id?: string | null
  pinned?: boolean
  locked?: boolean
  archived?: boolean
  subagent_count?: number
  model_override?: string | null
  permission_mode: PermissionMode
  status: SessionStatus
  head_event_id?: string | null
  total_tokens: number
  total_cost_usd: number
  created_at: string
  updated_at: string
}

export interface UserAttachment {
  id: string
  name: string
  mime_type: string
  size_bytes: number
  kind: 'image' | 'document' | 'code' | 'workspace_file' | 'workspace_folder'
  saved_path?: string | null
  workspace_path?: string | null
  preview_url?: string | null
  text_excerpt?: string | null
}

export interface SessionEvent {
  id: string
  session_id: string
  parent_id?: string | null
  branch_index: number
  role: 'system' | 'user' | 'assistant' | 'tool'
  kind: 'message' | 'thinking' | 'tool_call' | 'tool_result' | 'compaction_checkpoint' | 'system_note'
  content_json: Record<string, any>
  tokens_in: number
  tokens_out: number
  cache_read_tokens: number
  cost_usd: number
  created_at: string
}

export interface ApprovalRecord {
  id: string
  session_id: string
  call_id: string
  tool_name: string
  args_preview: string
  risk: 'safe' | 'moderate' | 'dangerous'
  status: string
  resolved_by?: string | null
  created_at: string
}

export type ExecutionTier = 'instant' | 'standard' | 'orchestrated'

export interface BrainstormOption {
  id: string
  title: string
  summary: string
  pros: string[]
  cons: string[]
  blast_radius: string
  reversibility: string
  safety_score: number
  testability_score: number
  touched_files?: string[]
  rollback_steps?: string[]
  risks?: string[]
  recommended: boolean
}

export type PlanStepStatus = 'pending' | 'in_progress' | 'completed' | 'blocked'

export interface PlanStep {
  id: string
  title: string
  status: PlanStepStatus
  depends_on: string[]
  verification?: string | null
}

export interface ExecutionPlan {
  id: string
  goal: string
  steps: PlanStep[]
  rubric_warnings?: string[]
  updated_at: string
}

export type AskUserKind =
  | 'option_list'
  | 'question_flow'
  | 'recommendation'
  | 'data_input'
  | 'feedback'

export type AskUserSelectionMode = 'single' | 'multi' | 'multiple'

export interface AskUserField {
  id: string
  label: string
  description?: string
  placeholder?: string
  default_value?: string | null
  required?: boolean
  secret?: boolean
  multiline?: boolean
}

export interface AskUserStep {
  id: string
  question: string
  description?: string
  selection_mode?: AskUserSelectionMode
  options: ClarificationOption[]
  min_selections?: number | null
  max_selections?: number | null
}

export interface AskUserRecommendation {
  title: string
  summary: string
  rationale?: string
  confidence?: string
  pros?: string[]
  cons?: string[]
  accept_label?: string
  alternatives_label?: string
}

export interface AskUserResolution {
  selected_option_id?: string
  selected_option_ids?: string[]
  step_answers?: Record<string, string[]>
  field_values?: Record<string, string>
  custom_answer?: string | null
  rating?: string | null
}

export interface ClarificationDecisionNote {
  kind?: AskUserKind
  title?: string
  question: string
  context?: string
  options?: ClarificationOption[]
  steps?: AskUserStep[]
  recommendation?: AskUserRecommendation | null
  selected_option_id: string
  selected_option_ids?: string[]
  step_answers?: Record<string, string[]>
  field_values?: Record<string, string>
  custom_answer?: string | null
  rating?: string | null
  resolved_by: string
  auto_resolved: boolean
  needs_user_input?: boolean
}

export type BrainstormStage = 'exploring' | 'refined' | 'committed'

export interface BrainstormSpec {
  id: string
  stage?: BrainstormStage
  parent_spec_id?: string | null
  problem: string
  invariants: string[]
  assumptions?: string[]
  blind_spots?: string[]
  decision_criteria?: string[]
  options: BrainstormOption[]
  selected_option_id: string
  selection_rationale: string
  critique?: string[]
  open_questions: string[]
  pre_mortem?: string[]
  verification_plan: string[]
  rubric_warnings?: string[]
  created_at: string
}

export interface ClarificationOption {
  id: string
  label: string
  description: string
  recommended: boolean
}

export interface ClarificationRecord {
  id: string
  session_id: string
  kind?: AskUserKind
  title?: string
  question: string
  context: string
  selection_mode?: AskUserSelectionMode
  options: ClarificationOption[]
  steps?: AskUserStep[]
  fields?: AskUserField[]
  recommendation?: AskUserRecommendation | null
  allow_custom?: boolean
  allow_auto_default?: boolean
  recommended_option_id: string
  status: string
  selected_option_id?: string | null
  selected_option_ids?: string[]
  step_answers?: Record<string, string[]>
  field_values?: Record<string, string>
  custom_answer?: string | null
  rating?: string | null
  resolved_by?: string | null
  created_at: string
}

export interface OrchestratorStatus {
  tier: ExecutionTier
  stage: string
  detail: string
  model?: string | null
}

export type TaskKind =
  | 'shell'
  | 'build'
  | 'dev'
  | 'debug'
  | 'script'
  | 'cron'
  | 'browser'
  | 'subagent'

export interface TaskKindMeta {
  id: TaskKind
  label: string
  subdir: string
  description: string
}

export interface HubCategoryMeta {
  id: string
  label: string
  subdir: string
  description: string
}

export interface HubEntry {
  category: string
  rel_path: string
  is_dir: boolean
  size_bytes: number
  modified_at: string
}

export interface BackgroundJob {
  id: string
  session_id: string
  kind?: TaskKind
  label?: string | null
  command: string
  workspace_dir: string
  pid?: number | null
  status: 'running' | 'completed' | 'failed' | 'stopped' | 'interrupted'
  exit_code?: number | null
  log_path: string
  bytes_written: number
  started_at: string
  finished_at?: string | null
}

export interface JobReadChunk {
  job: BackgroundJob
  offset: number
  next_offset: number
  total_bytes: number
  content: string
}

export interface QueuedPrompt {
  id: string
  session_id: string
  text: string
  status: string
  created_at: string
}

export interface SubagentRoleDescriptor {
  id: string
  label: string
  description: string
  model_tier: 'fast' | 'plan' | 'lead' | 'advisor'
  default_workspace: 'inherit' | 'worktree'
  max_iterations: number
  read_only: boolean
  can_spawn_children: boolean
}

export interface SubagentRecord {
  id: string
  parent_session_id: string
  role: string
  depth: number
  goal: string
  status: 'running' | 'completed' | 'failed' | 'killed' | 'interrupted'
  workspace_mode: 'inherit' | 'worktree'
  workspace_dir: string
  worktree_branch?: string | null
  model?: string | null
  summary?: string | null
  structured_output?: any
  diff_stat?: string | null
  changed_files: string[]
  tokens_used: number
  cost_usd: number
  tree_tokens?: number
  tree_cost_usd?: number
  descendant_count?: number
  resume_count?: number
  started_at: string
  finished_at?: string | null
}

export interface WorktreeDiffReport {
  agent_id: string
  branch: string
  worktree_path: string
  repo_root: string
  base_commit?: string | null
  dirty_baseline?: boolean
  has_changes: boolean
  changed_files: string[]
  diff_stat: string
  patch_preview: string
  merged: boolean
  cleaned_up: boolean
}

export type SessionTaskStatus = 'pending' | 'in_progress' | 'blocked' | 'done' | 'failed'

export interface SessionTask {
  id: string
  session_id: string
  branch_event_id?: string | null
  title: string
  description: string
  active_label?: string | null
  status: SessionTaskStatus
  depends_on: string[]
  owner_agent?: string | null
  verification_cmd?: string | null
  verification_evidence?: string | null
  notes?: string | null
  priority: number
  created_at: string
  updated_at: string
}

export type RewindMode = 'code_and_conversation' | 'code_only' | 'conversation_only'

export interface WorkspaceCheckpoint {
  id: string
  session_id: string
  turn_id: string
  event_id?: string | null
  workspace_dir: string
  backend: 'shadow_git' | 'content_blobs'
  pre_ref: string
  post_ref?: string | null
  trigger_tool: string
  label: string
  changed_files: string[]
  is_safety_backup: boolean
  created_at: string
}

export interface CheckpointDiffReport {
  checkpoint_id: string
  session_id: string
  workspace_dir: string
  changed_files: string[]
  manual_edit_conflicts: string[]
  diff_stat: string
  patch_preview: string
}

export interface RewindReport {
  checkpoint_id: string
  session_id: string
  mode: RewindMode
  restored_files: string[]
  deleted_files: string[]
  preserved_manual_edits: string[]
  skipped_symlinks: number
  safety_checkpoint_id?: string | null
  new_head_event_id?: string | null
  rewind_summary?: string | null
}

export interface DaemonTelemetry {
  pid: number
  uptime_secs: number
  rss_bytes: number
  db_size_bytes: number
  active_sessions: number
  active_jobs?: number
  pending_approvals: number
  daily_cost_usd: number
  total_cost_usd: number
  cache_hit_pct: number
  telegram_connected: boolean
  telegram_bot_username?: string | null
}

export interface VaultStats {
  exists: boolean
  encrypted: boolean
  cipher: string
  path: string
  size_bytes: number
  key_count: number
  key_names: string[]
}

export interface DailyActivityPoint {
  date: string
  events: number
  turns: number
  tool_calls: number
  tokens: number
  cache_read_tokens: number
  cost_usd: number
}

export interface ToolUsageStat {
  name: string
  calls: number
  errors: number
  avg_duration_ms: number
}

export interface ModelUsageStat {
  provider: string
  model: string
  calls: number
  tokens: number
  cache_read_tokens: number
  cost_usd: number
}

export interface StorageSlice {
  id: string
  label: string
  path: string
  bytes: number
  files: number
}

export interface DashboardCounts {
  sessions: number
  messages: number
  tool_calls: number
  memories: number
  skills_enabled: number
  skills_total: number
  cron_jobs: number
  goal_loops: number
  background_jobs: number
  subagents: number
  checkpoints: number
  mcp_servers: number
  paired_peers: number
}

export interface DashboardAnalytics {
  telemetry: DaemonTelemetry
  vault: VaultStats
  counts: DashboardCounts
  total_storage_bytes: number
  storage: StorageSlice[]
  daily_activity: DailyActivityPoint[]
  top_tools: ToolUsageStat[]
  top_models: ModelUsageStat[]
  channels: Record<string, number>
  streak_days: number
  active_days: number
  total_tokens: number
  total_cache_read_tokens: number
  generated_at: string
}

export type AvatarFrameStyle =
  | 'squircle'
  | 'bare'
  | 'circle'
  | 'soft_tint'
  | 'accent_solid'
  | 'ring'

export type AgentAvatarStyle =
  | 'liquid_halo'
  | 'fox_geometric'
  | 'fox_line'
  | 'fox_cute'
  | 'fox_origami'
  | 'fox_kitsune'
  | 'fox_side'
  | 'fox_sleeping'
  | 'fox_crest'
  | 'fox_cyber'
  | 'halaska_orb'
  | 'libraries_thinking_orb'
  | 'aicss_orb'
  | 'chatcn_motif'
  | 'icon_bot'
  | 'icon_brain'
  | 'icon_cpu'
  | 'icon_terminal'
  | 'icon_zap'
  | 'icon_shield'
  | 'icon_activity'
  | 'icon_braces'
  | 'icon_globe'
  | 'pulse_ring'
  | 'matrix_dot'
  | 'minimal_dot'
  | 'hidden'

export type UserAvatarStyle =
  | 'icon_user'
  | 'user_circle'
  | 'user_round'
  | 'user_check'
  | 'user_code'
  | 'user_crown'
  | 'user_glasses'
  | 'user_smile'
  | 'user_hoodie'
  | 'monogram'
  | 'hidden'

export interface ColorTokens {
  background: string
  surface: string
  card: string
  border: string
  foreground: string
  muted: string
  primary: string
  primary_foreground: string
  accent: string
  destructive: string
  success: string
  warning: string
}

export interface SurfaceChromeOverride {
  border?: string
  radius?: string
  bg?: string
  border_width_px?: number
  border_color?: string
  radius_px?: number
  bg_color?: string
  bg_opacity?: number
}

export type AgentFlowPillar = 'chain' | 'parallel_cards' | 'unified_thinking'
export type TimestampFormat = 'time_12h' | 'time_24h' | 'relative'
export type ArtifactDisplayStyle = 'rich' | 'compact' | 'raw' | 'hidden'
export type ArtifactKindKey =
  | 'math'
  | 'mermaid'
  | 'json'
  | 'ansi'
  | 'commit'
  | 'tests'
  | 'package'
  | 'schema'
  | 'deploy'
  | 'genui'

export interface ComponentSlots {
  composer: {
    shell_variant:
      | 'floating_card'
      | 'pill_capsule'
      | 'minimal_bar'
      | 'glass_dock'
      | 'motion_brew_prompt'
      | 'beui_pro_input'
    shell_border_style?: 'inherit' | 'hairline' | 'crisp' | 'accent_focus' | 'dashed' | 'none'
    shell_bg_style?: 'inherit' | 'card' | 'surface' | 'glass' | 'canvas' | 'transparent'
    shell_radius_style?: 'inherit' | 'sharp' | 'rounded' | 'soft' | 'pill'
    model_picker_style:
      | 'drilldown'
      | 'chatcn_model_picker'
      | 'kokonut_model_selector'
      | 'beui_pro_model_picker'
      | 'easyui_model_picker'
      | 'split_pane'
      | 'compact_inline'
      | 'rareui_picker'
    model_trigger_chrome?:
      | 'bordered_filled'
      | 'border_only'
      | 'background_only'
      | 'accent_tint'
      | 'glass_pill'
      | 'mono_tag'
      | 'soft_dot'
      | 'icon_circle'
      | 'minimal_bare'
    model_trigger_display?: 'full' | 'icon_hover_expand' | 'icon_only'
    permission_trigger_display?: 'full' | 'icon_hover_expand' | 'icon_only'
    zmode_trigger_display?: 'full' | 'icon_hover_expand' | 'icon_only'
    model_picker_show_provider?: boolean
    model_picker_show_icon?: boolean
    model_picker_effort_display?: 'hidden' | 'icon_only' | 'icon_and_label'
    send_button_shape: 'rounded_square' | 'chatcn_send' | 'circle' | 'pill_label'
    send_button_icon: 'arrow_up' | 'send' | 'sparkles' | 'corner_up'
    context_meter:
      | 'progress_ring'
      | 'chatcn_context_meter'
      | 'uistacks_meter'
      | 'smoothui_meter'
      | 'kokonut_meter'
      | 'beui_pro_meter'
      | 'motion_brew_ring'
      | 'linear_bar'
      | 'compact_text'
      | 'hidden'
    context_meter_chrome?: 'bordered_filled' | 'border_only' | 'background_only' | 'minimal_bare'
    action_pills: 'soft_tint' | 'outline' | 'ghost' | 'solid_chip'
    border_animation?:
      | 'border_beam_md'
      | 'border_beam_sm'
      | 'border_beam_line'
      | 'border_beam_pulse_out'
      | 'border_beam_pulse_in'
      | 'accent_orbit'
      | 'accent_shimmer_edge'
      | 'accent_breathe_halo'
      | 'none'
    animation_trigger?: 'while_working' | 'always' | 'on_focus' | 'off'
    beam_color_variant?:
      | 'theme_accent'
      | 'colorful'
      | 'mono'
      | 'ocean'
      | 'sunset'
      | 'forest'
      | 'candy'
      | 'ice'
      | 'gold'
    beam_strength?: number
    show_attach: boolean
    show_policy: boolean
    show_streaming_toggle: boolean
    show_thinking_control?: boolean
    thinking_selector_style?:
      | 'grid_pills'
      | 'aicss_reasoning_effort'
      | 'magnetic_tick_slider'
      | 'thermal_flame_slider'
      | 'transitions_magnetic_slider'
      | 'breeze_dot_slider'
      | 'chatcn_reasoning_effort'
      | 'uistacks_effort_slider'
    connectors_strip_style?: 'uistacks_strip' | 'compact_dots' | 'minimal_count' | 'hidden'
    show_chat_mode_toggle?: boolean
    chat_mode_toggle_style?: 'uistacks_toggle' | 'pill_switch' | 'minimal_icon' | 'hidden'
    show_concise_toggle?: boolean
    concise_button_style?:
      | 'split_pill'
      | 'accent_solid'
      | 'soft_tint'
      | 'outline_mono'
      | 'minimal_ghost'
      | 'glass_pill'
      | 'icon_capsule'
      | 'dot_badge'
      | 'segmented_bar'
    concise_button_shape?: 'pill' | 'rounded' | 'square'
    concise_button_chrome?: 'bordered_filled' | 'border_only' | 'background_only' | 'minimal_bare'
    concise_button_accent?: string
  }
  left_menubar: {
    frame_style:
      | 'flush_border'
      | 'floating_card'
      | 'compact_rail'
      | 'motion_brew_nav'
      | 'responsive_sidebar'
    sidebar_border_style?: 'inherit' | 'hairline' | 'crisp' | 'none'
    sidebar_bg_style?: 'inherit' | 'surface' | 'canvas' | 'card' | 'glass'
    collapsed_rail_style?: 'floating_pill' | 'flush_rail' | 'minimal_toggle'
    new_session_style: 'vermilion_soft' | 'solid_primary' | 'outline_minimal' | 'pill_soft'
    session_item_style: 'soft_fill' | 'left_accent_bar' | 'bordered_card' | 'minimal_text'
    show_telemetry_badge: boolean
    show_search?: boolean
    show_projects?: boolean
    show_chat_timestamps?: boolean
    show_profile_menu?: boolean
    profile_menu_style?: 'motion_brew_profile' | 'compact_card' | 'minimal_row'
  }
  right_menubar: {
    dock_style:
      | 'floating_capsule'
      | 'attached_rail'
      | 'glass_pill'
      | 'vengeance_glass_dock'
      | 'skiper98_vtooltip'
      | 'minimal_strip'
    dock_border_style?: 'inherit' | 'hairline' | 'crisp' | 'none'
    dock_bg_style?: 'inherit' | 'surface' | 'card' | 'glass' | 'transparent'
    active_indicator: 'vermilion_pill' | 'solid_accent' | 'side_bar' | 'dot_indicator'
    show_mode_toggle?: boolean
    show_search_button?: boolean
    show_streaming_toggle?: boolean
    show_zmode_control?: boolean
    show_policy_control?: boolean
  }
  preview_sidebar?: {
    shell_style?: 'attached_split' | 'floating_sheet' | 'frosted_glass' | 'minimal_canvas'
    tab_style?: 'pill_tabs' | 'underline_tabs' | 'minimal_text' | 'compact_chips'
    width_preset?: 'compact' | 'balanced' | 'wide'
    animation_style?: 'smooth_glide' | 'spring_snap' | 'crisp_fade' | 'instant'
    page_badge_style?: 'floating_pill' | 'minimal_corner' | 'hidden'
    auto_hide_dock?: boolean
    show_open_new_tab_button?: boolean
    show_website_preview_trigger?: boolean
    open_local_links_in_sidebar?: boolean
  }
  desktop_titlebar?: {
    layout_mode?: 'pinned' | 'auto_hide' | 'sidebar_integrated'
    style?: 'minimal' | 'surface_bar' | 'glass_bar' | 'accent_line'
    controls_style?: 'minimal_icons' | 'soft_pills' | 'bordered_keys' | 'accent_close' | 'macos_dots'
    controls_side?: 'right' | 'left'
    height_px?: number
    show_brand?: boolean
    show_logo?: boolean
    show_title?: boolean
    show_active_context?: boolean
    show_zoom_controls?: boolean
    zoom_style?: 'bordered_pill' | 'borderless' | 'soft_surface' | 'minimal_ghost' | 'segmented'
    window_border_style?: 'transparent' | 'theme_subtle' | 'theme_crisp' | 'theme_accent'
    show_in_browser?: boolean
  }
  chat_page: {
    chat_style_preset?: string
    agent_flow_pillar?: AgentFlowPillar
    background:
      | 'clean'
      | 'dot_grid'
      | 'fine_grid'
      | 'cross_grid'
      | 'top_glow'
      | 'bottom_glow'
      | 'vignette'
      | 'diagonal_hatch'
    content_width: 'narrow' | 'balanced' | 'wide' | 'xl' | 'ultra' | 'full' | 'custom'
    welcome_layout?: 'centered_composer' | 'top_hero' | 'compact_greeting' | 'minimal_blank'
    welcome_starter_style?: 'minimal_chips' | 'hairline_cards' | 'prompt_list' | 'hidden'
    welcome_show_glow?: boolean
    chat_header_style?: 'auto_minimal' | 'floating_pill' | 'always_bar' | 'hidden'
    chat_header_border?: 'hairline' | 'subtle' | 'none'
    chat_header_bg?: 'transparent' | 'surface_blur' | 'surface_solid'
    mode_indicator_style?: 'subtle_tint' | 'top_hairline' | 'corner_watermark' | 'none'
    mode_float_menu_style?:
      | 'drawer_plan_bar'
      | 'drawer_plan_checklist'
      | 'drawer_compact_mono'
      | 'drawer_accent_rail'
      | 'floating_pill'
      | 'glass_bar'
      | 'minimal_chip'
      | 'compact_badge'
    mode_float_menu_position?:
      | 'top_center'
      | 'bottom_above_composer'
      | 'top_right'
      | 'bottom_right'
    turn_spacing?: 'compact' | 'balanced' | 'airy'
    prose_density?: 'compact' | 'comfortable' | 'editorial'
    show_user_label?: boolean
    assistant_surface_border?: 'inherit' | 'hairline' | 'accent_left' | 'top_rule' | 'dashed' | 'none'
    assistant_surface_bg?:
      | 'inherit'
      | 'transparent'
      | 'surface_tint'
      | 'card_solid'
      | 'canvas_match'
      | 'glass'
    assistant_surface_radius?: 'inherit' | 'sharp' | 'rounded' | 'soft'
    user_bubble:
      | 'soft_card'
      | 'chatcn_message'
      | 'easeui_bubble'
      | 'notched_tail'
      | 'offset_editorial'
      | 'beveled_corner'
      | 'kryptonite_bubble'
      | 'accent_tint'
      | 'solid_accent'
      | 'minimal_border'
      | 'background_only'
      | 'borderless_minimal'
      | 'pill'
    user_bubble_border?:
      | 'inherit'
      | 'hairline'
      | 'crisp'
      | 'accent_edge'
      | 'accent_left'
      | 'dashed'
      | 'none'
    user_bubble_bg?:
      | 'inherit'
      | 'card'
      | 'surface'
      | 'accent_tint'
      | 'accent_solid'
      | 'transparent'
    model_badge_style?:
      | 'bordered_chip'
      | 'border_only'
      | 'soft_fill'
      | 'accent_tint'
      | 'minimal_text'
      | 'hidden'
    thinking_style:
      | 'collapsible_steps'
      | 'chatcn_reasoning'
      | 'kobra_reasoning'
      | 'transitions_reasoning'
      | 'aimran_stretchtext'
      | 'accent_rail_scroll'
      | 'terminal_monologue'
      | 'inline_quote'
      | 'minimal_bar'
      | 'hidden'
    tool_card_style:
      | 'aui_smart'
      | 'aui_tool_call'
      | 'aui_tool_call_icon'
      | 'aui_code_runner'
      | 'aui_terminal_block'
      | 'beui_tool_result'
      | 'pill_chips'
      | 'detailed_card'
      | 'terminal_line'
    show_avatars: boolean
    agent_avatar_frame?: AvatarFrameStyle
    agent_avatar_color?: string
    user_avatar?: UserAvatarStyle
    user_avatar_frame?: AvatarFrameStyle
    user_avatar_color?: string
    scroller_style: 'beui_rail' | 'beui_scroller' | 'chatcn_scroll' | 'aui_conversation_map' | 'smooth' | 'native'
    streaming_style:
      | 'beui_stream'
      | 'beui_streaming'
      | 'chatcn_streaming_text'
      | 'breeze_blur_reveal'
      | 'aicss_streaming_text'
      | 'transitions_stream'
      | 'smoothui_response'
      | 'rareui_streaming'
      | 'halaska_streaming_text'
      | 'interior_stream'
      | 'kobra_stream'
      | 'easeui_stream'
      | 'rareui_stream'
      | 'aui_streaming_text'
      | 'editorial'
    emphasis_style?: 'accent' | 'kobra_marker' | 'accent_glow' | 'marker_stroke' | 'neutral_bold'
    heading_style?: 'accent' | 'accent_bar' | 'accent_underline' | 'soft_tint' | 'neutral'
    message_actions_style?: 'aui_message_actions' | 'beui_inline' | 'minimal'
    approval_style:
      | 'drawer_minimal'
      | 'drawer_scope_clean'
      | 'drawer_scope_audit'
      | 'drawer_hold_confirm'
      | 'drawer_keycap_bar'
      | 'drawer_compact_mono'
      | 'aui_permission_grant'
      | 'aui_approval_card'
      | 'uistacks_approval_request'
      | 'kokonut_approval'
      | 'beui_approval'
      | 'beui_approval_card'
      | 'beui_tool_approval'
      | 'beautifului_approval_card'
      | 'chatcn_approval'
      | 'ai_elements_confirmation'
      | 'easeui_approval'
      | 'easeui_tool_approval'
      | 'compact_card'
    activity_style:
      | 'aui_tool_call_icon'
      | 'chatcn_tool_call'
      | 'chatcn_run_status'
      | 'kokonut_tool_calls'
      | 'aui_tool_call'
      | 'aui_smart'
      | 'beui_tool_result'
      | 'beui_activity'
      | 'easeui_tool_chip'
      | 'aui_run_activity'
      | 'aui_tool_timeline'
      | 'aui_terminal_block'
      | 'aui_code_runner'
      | 'detailed_card'
      | 'terminal_line'
      | 'minimal_pills'
      | 'hidden'
    loading_style?:
      | 'beui_loader'
      | 'chatcn_thinking_indicator'
      | 'uistacks_thinking_state'
      | 'uistacks_typing_indicator'
      | 'uistacks_generation_progress'
      | 'beui_pro_thinking'
      | 'transitions_thinking'
      | 'transitions_matrix'
      | 'kokonut_loading'
      | 'easeui_pixel_loader'
      | 'rareui_ai_status'
      | 'aui_thinking_indicator'
      | 'aui_loading_dots'
      | 'aui_loading_squares'
      | 'aui_loading_rounded'
    diff_style?:
      | 'aui_code_diff'
      | 'chatcn_diff'
      | 'beui_file_diff'
      | 'beui_pro_diff'
      | 'kokonut_diff'
      | 'aui_reviewable_diff'
      | 'minimal_inline'
    shell_style?:
      | 'aui_terminal_block'
      | 'chatcn_terminal'
      | 'aimran_copy_cmd'
      | 'aui_code_runner'
      | 'minimal_mono'
    code_block_style?:
      | 'aui_code_runner'
      | 'chatcn_code_block'
      | 'rareui_code_block'
      | 'aimran_copy_command'
      | 'shadcn_code_block'
      | 'beui_code_block'
      | 'kobra_code_block'
      | 'easeui_code_block'
      | 'halaska_copy_input'
      | 'chatcn_snippet'
      | 'kobra_code'
      | 'easeui_code'
      | 'rareui_code'
      | 'aimran_copy_cmd'
      | 'minimal_code'
      | 'bordered_code'
    error_state_style?:
      | 'aui_error_card'
      | 'chatcn_notice_cards'
      | 'easeui_alert'
      | 'beui_alert'
      | 'compact_bar'
      | 'minimal_text'
    stopped_run_style?: 'aui_stopped_run' | 'compact_banner' | 'accent_rail' | 'minimal_notice'
    file_tree_style?: 'aui_file_tree' | 'compact_list' | 'minimal_flat' | 'bordered_panel'
    web_search_style?:
      | 'aui_web_search'
      | 'chatcn_web_fetch'
      | 'uistacks_web_search_progress'
      | 'rareui_web_search'
      | 'compact_cards'
      | 'minimal_links'
    show_day_separators?: boolean
    loader_variant:
      | 'transitions_matrix_scan'
      | 'transitions_matrix_twinkle'
      | 'transitions_matrix_orbit'
      | 'transitions_matrix_pulse'
      | 'aicss_orb'
      | 'easeui_pixel_loader'
      | 'libraries_thinking_orb'
      | 'halaska_orb'
      | 'dot-matrix'
      | 'dots'
      | 'bars'
      | 'spinner'
      | 'comet'
      | 'morph'
      | 'metaballs'
      | 'newton'
      | 'helix'
      | 'dither'
      | 'ascii'
      | 'ascii-line'
      | 'ascii-braille'
      | 'ascii-blocks'
      | 'ascii-bounce'
      | 'scramble'
      | 'percent'
    show_citations: boolean
    citations_style?:
      | 'beui_citations'
      | 'beui_kit_citations'
      | 'beui_inline_badge'
      | 'chatcn_source_document'
      | 'aicss_inline_citations'
      | 'smoothui_sources'
      | 'ai_elements_sources'
      | 'uistacks_citation_row'
      | 'uistacks_citation'
      | 'kokonut_citations'
      | 'minimal_pills'
    token_format?: 'compact_whole' | 'compact_decimal' | 'grouped' | 'raw'
    skill_badge_style?:
      | 'aui_memory_chips'
      | 'chatcn_memory_chip'
      | 'pill_glow'
      | 'minimal_outline'
      | 'segmented_tag'
      | 'accent_solid'
      | 'compact_chip'
      | 'hidden'
    skill_badge_placement?: 'header_inline' | 'below_header' | 'steps_row'
    memory_badge_style?:
      | 'inherit'
      | 'aui_memory_chips'
      | 'chatcn_memory_chip'
      | 'compact_pills'
      | 'minimal_text'
      | 'hidden'
    memory_badge_placement?: 'inherit' | 'header_inline' | 'below_header' | 'steps_row'
    timestamp_format?: TimestampFormat
    task_list_style?:
      | 'minimal_rings'
      | 'minimal_accent_arc'
      | 'minimal_numbered'
      | 'minimal_checklist'
      | 'minimal_compact_mono'
      | 'beui_todo'
      | 'originui_checkbox'
      | 'aui_todo_list'
      | 'microkit_ring_check'
      | 'kokonut_ai_todo'
      | 'chatcn_plan'
      | 'chatcn_todo_list'
      | 'smoothui_task_list'
      | 'rareui_task_list'
      | 'kokonut_todo'
      | 'ai_elements_queue'
      | 'chatcn_task'
      | 'ai_elements_task'
      | 'uistacks_plan_card'
      | 'uistacks_checks_list'
      | 'interior_task_steps'
      | 'dissolve_task_check'
      | 'kobra_task_list'
      | 'kobra_plan_card'
    question_style?:
      | 'minimal_hairline'
      | 'minimal_rail'
      | 'minimal_sheet'
      | 'minimal_pills'
      | 'minimal_terminal'
      | 'aui_question_flow'
      | 'beui_approval_card'
      | 'chatcn_questionnaire'
      | 'uistacks_clarifying_question'
      | 'beui_pro_questionnaire'
      | 'kobra_question_card'
    restore_points_style?:
      | 'uistacks_restore_points'
      | 'chatcn_checkpoint'
      | 'classic_popover'
      | 'compact_list'
    execution_flow_mode?:
      | 'interleaved_chain'
      | 'unified_thinking'
      | 'split_two_cards'
      | 'live_summary_bar'
      | 'chatcn_trace_group'
      | 'uistacks_agent_thread'
      | 'tui_stream'
      | 'step_cards'
      | 'compact_rail'
      | 'grouped_legacy'
    chain_card_style?:
      | 'subtle_surface'
      | 'elevated_card'
      | 'flat_panel'
      | 'glass_surface'
      | 'transparent'
    chain_border_style?: 'hairline' | 'accent_rail' | 'dashed' | 'double_edge' | 'none'
    chain_bg_fill?:
      | 'surface_tint'
      | 'card_solid'
      | 'canvas_match'
      | 'accent_wash'
      | 'transparent'
    chain_connector_style?: 'solid_rail' | 'tree_ascii' | 'dotted_rail' | 'step_nodes' | 'none'
    chain_radius_style?: 'inherit' | 'sharp' | 'rounded' | 'soft'
    chain_padding_style?: 'compact' | 'balanced' | 'comfortable' | 'spacious'
    show_intermediate_notes?: boolean
    chain_auto_expand_live?: boolean
    chain_collapse_on_complete?: boolean
    chain_default_open?: boolean
    split_cards_layout?: 'side_by_side' | 'stacked'
    element_border_style?: 'inherit' | 'hairline' | 'crisp' | 'accent_left' | 'dashed' | 'none'
    element_bg_style?:
      | 'inherit'
      | 'surface'
      | 'surface_tint'
      | 'card'
      | 'card_solid'
      | 'canvas'
      | 'tinted'
      | 'transparent'
    code_wrap_lines?: boolean
    divider_style?:
      | 'classic_line'
      | 'chatcn_divider'
      | 'aui_day_separator'
      | 'pill_badge'
      | 'dotted_label'
      | 'accent_hairline'
    markdown_style?:
      | 'default'
      | 'chatcn_markdown'
      | 'compact_docs'
      | 'editorial_warm'
      | 'terminal_mono'
    notice_banner_style?: 'chatcn_banners' | 'compact_strip' | 'minimal_inline'
    selection_toolbar_style?: 'chatcn_floating' | 'compact_pill' | 'hidden'
    rich_blocks_style?: 'chatcn_rich' | 'compact_cards' | 'raw_code'
    artifact_styles?: Record<string, ArtifactDisplayStyle>
    component_chrome?: Record<string, SurfaceChromeOverride>
    // Official ChatCN + BeUI Chat Page & Composer configuration
    chatcn_mode?: 'interleaved' | 'calm_status' | 'vertical_stream'
    chatcn_message_layout?: 'auto' | 'flat' | 'compact' | 'beui_message' | 'beui_bubble'
    chatcn_reasoning_variant?:
      | 'minimal'
      | 'inline'
      | 'card'
      | 'aicss_thinking_reasoning'
      | 'ai_elements_cot'
      | 'kokonut_reasoning'
      | 'beui_agent_activity'
      | 'beautifului_thinking_state'
      | 'beui_reasoning'
      | 'kobra_reasoning'
      | 'transitions_reasoning'
      | 'aimran_stretchtext'
      | 'accent_rail_scroll'
      | 'terminal_monologue'
    chatcn_reasoning_live_visibility?: 'auto_collapse' | 'always_hide' | 'always_show'
    chatcn_tool_variant?:
      | 'inline'
      | 'inline_run_status'
      | 'inline_aui_merged'
      | 'inline_aui_run_status'
      | 'beui_aui_merged'
      | 'beui_aui_run_status'
      | 'card'
      | 'aui_tool_call'
      | 'aui_tool_timeline'
      | 'aui_run_activity'
      | 'kokonut_tool_calls'
      | 'ai_elements_tool'
      | 'beui_activity'
      | 'beui_tool_result'
      | 'beautifului_tool_chips'
      | 'easeui_tool_chip'
      | 'chatcn_trace'
      | 'chatcn_trace_group'
      | 'shadcn_trace'
      | 'reactbits_call_chip'
    chatcn_tool_status_style?:
      | 'duration_check'
      | 'reactbits_status_mark'
      | 'reactbits_call_chip'
      | 'chatcn_run_status'
      | 'chatcn_run_status_plain'
      | 'status_pill'
      | 'dot_duration'
      | 'duration_only'
      | 'hidden'
    chatcn_tool_status_show_duration?: boolean
    chatcn_thinking_variant?:
      | 'label'
      | 'rareui_icon_shimmer'
      | 'icon_only_phase'
      | 'timer'
      | 'motif'
      | 'aicss_thinking_reasoning'
      | 'aicss_orb'
      | 'transitions_thinking_states'
      | 'uistacks_thinking_state'
      | 'halaska_orb'
      | 'libraries_thinking_orb'
      | 'rareui_ai_status'
      | 'ai_elements_shimmer'
      | 'beui_shimmer'
      | 'beui_pro_thinking'
      | 'beautifului_thinking_state'
      | 'aui_thinking_indicator'
      | 'easeui_pixel_loader'
      | 'kokonut_loading'
      | 'beui_loader'
      | 'pulse_glow'
      | 'typewriter_reveal'
      | 'wave_bounce'
      | 'blur_focus'
      | 'gradient_accent'
    chatcn_run_status_variant?:
      | 'transitions_states'
      | 'transitions_slide_swap'
      | 'transitions_fade_scale'
      | 'word_flip'
      | 'beui_reasoning_cascade'
      | 'beui_reasoning_swap'
      | 'beui_reasoning_scramble'
      | 'phase_stepper'
      | 'terminal_status'
      | 'floating_ribbon'
      | 'aui_run_activity'
      | 'aicss_orb'
      | 'rareui_ai_status'
      | 'uistacks_thinking_state'
      | 'uistacks_generation_progress'
      | 'halaska_orb'
      | 'libraries_thinking_orb'
      | 'plain'
      | 'badge'
      | 'beui_progress'
      | 'live_bar'
    chatcn_markdown_density?: 'default' | 'comfortable'
    chatcn_streaming_cadence?: boolean
    chatcn_streaming_caret?: boolean
    chatcn_composer_variant?:
      | 'default'
      | 'floating'
      | 'minimal'
      | 'hero'
      | 'fabrickit_textarea'
      | 'breeze_glow_prompt'
      | 'mvpblocks_v0_chat'
      | 'beui_prompt_input'
      | 'uistacks_docked'
      | 'tweenly_ai_input'
      | 'easyui_prompt_input'
      | 'motion_brew_prompt'
      | 'beui_pro_input'
    chatcn_composer_width?: 'compact' | 'balanced' | 'wide' | 'xl' | 'ultra' | 'match_stream'
    chatcn_send_button_shape?: 'round' | 'square'
    chatcn_context_meter_variant?:
      | 'ring'
      | 'bar'
      | 'aui_context_display'
      | 'smoothui_meter'
      | 'kokonut_meter'
      | 'uistacks_meter'
      | 'ai_elements_context'
      | 'beui_meter'
      | 'beui_pro_context_meter'
      | 'uiarc_usage_meter'
      | 'reactbits_context_meter'
      | 'orbui_context_meter'
    chatcn_empty_state_align?: 'center' | 'top'
    chatcn_suggestions_variant?: 'chips' | 'rows' | 'cards' | 'ai_elements_suggestions'
    chatcn_show_avatars?: boolean
    chatcn_show_meta?: boolean
    chatcn_code_line_numbers?: boolean
    chatcn_code_wrap?: boolean
    chatcn_show_permission_mode?: boolean
    chatcn_show_zmode?: boolean
    chatcn_show_context_meter?: boolean
    // ChatCN Surface Chrome (Borders, Corners, Backgrounds)
    chatcn_border_style?: 'default' | 'none' | 'hairline' | 'crisp' | 'accent_tint'
    chatcn_corner_style?: 'inherit' | 'sharp' | 'subtle' | 'rounded' | 'soft' | 'pill'
    chatcn_surface_bg?: 'default' | 'transparent' | 'subtle' | 'card' | 'elevated' | 'tinted'
    chatcn_composer_border?: 'inherit' | 'none' | 'hairline' | 'crisp' | 'accent_tint'
    chatcn_composer_corners?: 'inherit' | 'sharp' | 'subtle' | 'rounded' | 'soft' | 'pill'
    chatcn_composer_bg?: 'inherit' | 'transparent' | 'subtle' | 'card' | 'elevated' | 'tinted'
    // Full ChatCN Component Suite Controls
    chatcn_specialized_tools?: boolean
    chatcn_trace_grouping?: boolean
    chatcn_trace_variant?:
      | 'chatcn'
      | 'chatcn_trace_group'
      | 'beui_agent_activity'
      | 'kokonut_tool_calls'
      | 'aui_tool_timeline'
      | 'aui_run_activity'
      | 'shadcn_trace'
      | 'ai_elements_cot'
    chatcn_trace_group_variant?: 'chatcn' | 'beui_agent_activity' | 'aui_run_activity'
    chatcn_trace_density?: 'default' | 'compact'
    chatcn_show_feedback?: boolean
    chatcn_feedback_mode?: 'chips' | 'popover' | 'uistacks_feedback' | 'uistacks_feedback_form'
    chatcn_show_read_aloud?: boolean
    chatcn_show_cost_display?: boolean
    chatcn_cost_variant?: 'message' | 'run' | 'beui_pro_credits'
    chatcn_show_sources?: boolean
    chatcn_show_memory_chips?: boolean
    chatcn_show_inline_chips?: boolean
    chatcn_show_message_actions?: boolean
    chatcn_show_scroll_to_bottom?: boolean
    chatcn_show_dividers?: boolean
    chatcn_show_checkpoints?: boolean
    chatcn_show_system_notices?: boolean
    chatcn_show_safety_notices?: boolean
    chatcn_show_agent_notifications?: boolean
    chatcn_show_plan?: boolean
    chatcn_plan_placement?: 'agent_activity' | 'below_markdown' | 'hidden'
    chatcn_brainstorm_placement?: 'agent_activity' | 'below_markdown' | 'hidden'
    chatcn_changed_files_placement?: 'agent_activity' | 'below_markdown' | 'hidden'
    chatcn_clarification_trace_style?: 'qa_compact' | 'qa_minimal' | 'qa_card' | 'hidden'
    chatcn_enable_prompt_cards?: boolean
    chatcn_prompt_card_variant?:
      | 'chatgpt_canvas'
      | 'obsidian_framed'
      | 'editorial_sheet'
      | 'minimal_hairline'
      | 'accent_tinted'
      | 'mono_spec'
    chatcn_zcraft_card_variant?:
      | 'chatgpt_minimal'
      | 'soft_pill'
      | 'hairline_row'
      | 'accent_rail'
    chatcn_zcraft_icon_style?: 'colored' | 'monochrome' | 'theme_accent' | 'soft_tile'
    chatcn_media_gen_enabled?: boolean
    chatcn_image_gen_enabled?: boolean
    chatcn_image_gen_variant?:
      | 'beui_dither'
      | 'diffusion_veil'
      | 'laser_scanline'
      | 'pixel_matrix'
      | 'aurora_shimmer'
    chatcn_image_gen_size?: 'compact' | 'balanced' | 'fluid'
    chatcn_image_gen_badge_visibility?: 'hover_only' | 'always' | 'hidden'
    chatcn_image_gen_interactive?: boolean
    chatcn_image_gen_show_prompt?: boolean
    chatcn_video_gen_enabled?: boolean
    chatcn_video_gen_variant?:
      | 'beui_cinema_dither'
      | 'filmstrip_frames'
      | 'timeline_waveform'
      | 'shutter_aperture'
      | 'scan_reel'
    chatcn_video_player_style?: 'floating_pill' | 'minimal_bar' | 'cinema_dock'
    chatcn_video_gen_size?: 'compact' | 'balanced' | 'fluid'
    chatcn_video_gen_badge_visibility?: 'hover_only' | 'always' | 'hidden'
    chatcn_video_gen_interactive?: boolean
    chatcn_video_gen_show_prompt?: boolean
    chatcn_media_gen_size?: 'compact' | 'balanced' | 'fluid'
    chatcn_media_gen_interactive?: boolean
    chatcn_media_gen_show_prompt?: boolean
    chatcn_show_todo_list?: boolean
    todo_drawer_max_rows?: number
    todo_drawer_auto_hide_done?: boolean
    composer_queue_style?:
      | 'drawer_queue_clean'
      | 'drawer_queue_rows'
      | 'drawer_compact_chips'
      | 'drawer_mono_stack'
      | 'drawer_minimal_strip'
    composer_drawer_auto_expand_blocking?: boolean
    composer_drawer_show_switcher?: boolean
    composer_drawer_switcher_style?:
      | 'minimal_text'
      | 'underline_tabs'
      | 'soft_pills'
      | 'accent_tint'
      | 'bordered_pills'
      | 'segmented_bar'
    composer_drawer_header_divider?: boolean
    composer_drawer_animation?:
      | 'inherit'
      | 'transitions_dropdown'
      | 'spring_pop'
      | 'blur_rise'
      | 'gooey_morph'
      | 'slide_glide'
      | 'unfold_clip'
      | 'instant'
    composer_drawer_button_shape?: 'inherit' | 'pill' | 'rounded' | 'subtle' | 'sharp'
    composer_drawer_button_style?: 'inherit' | 'filled' | 'soft_tint' | 'outline' | 'ghost'
    composer_drawer_button_size?: 'inherit' | 'compact' | 'balanced' | 'comfortable'
    chatcn_show_subagents?: boolean
    chatcn_show_commit_cards?: boolean
    chatcn_enable_math?: boolean
    chatcn_enable_mermaid?: boolean
    chatcn_enable_json_viewer?: boolean
    chatcn_enable_ansi?: boolean
    chatcn_file_card_variant?: 'default' | 'chatcn_attachment' | 'compact' | 'uistacks_attachment' | 'beui_file_tree'
    chatcn_agent_card_variant?: 'card' | 'row' | 'ai_elements_agent'
    chatcn_rate_limit_variant?: 'inline' | 'docked' | 'beui_alert'
    agent_tree_rail_style?:
      | 'curved'
      | 'hierarchy_line'
      | 'ai_elements_cot'
      | 'dissolve_progress'
      | 'lp_check_timeline'
      | 'lp_route_pulse'
      | 'straight'
      | 'dotted'
      | 'step_nodes'
      | 'minimal'
    agent_tree_rail_animation?:
      | 'none'
      | 'dissolve_flow'
      | 'progressive_fill'
      | 'pulse_travel'
      | 'check_pop'
    agent_tree_show_icons?: boolean
    agent_tree_show_durations?: boolean
    agent_tree_density?: 'compact' | 'balanced' | 'spacious'
    worked_for_style?:
      | 'minimal'
      | 'icon_shimmer'
      | 'pulse_chevron'
      | 'timeline_spark'
      | 'sliding_badge'
      | 'pill'
      | 'bar'
      | 'card'
    worked_for_label_preset?:
      | 'worked_for'
      | 'completed_in'
      | 'crafted_in'
      | 'solved_in'
      | 'engineered_in'
      | 'processed_in'
      | 'custom'
    worked_for_custom_label?: string
    agent_activity_label_preset?:
      | 'agent_activity'
      | 'tool_trace'
      | 'execution_log'
      | 'actions_taken'
      | 'steps_run'
      | 'workbench'
      | 'custom'
    agent_activity_custom_label?: string
    scroll_to_bottom_style?:
      | 'floating_circle'
      | 'pill_label'
      | 'minimal_glass'
      | 'accent_ring'
      | 'compact_square'
      | 'shadow_drop'
    scroll_to_bottom_icon?:
      | 'arrow_down'
      | 'chevron_down'
      | 'chevrons_down'
      | 'corner_down'
      | 'move_down'
    scroll_to_bottom_position?: 'center' | 'left' | 'right'
    empty_greeting_mode?:
      | 'default'
      | 'time_of_day'
      | 'persona_adaptive'
      | 'personal_welcome'
      | 'minimal_focus'
      | 'custom'
    empty_subtitle_variant?:
      | 'classic'
      | 'persona_dynamic'
      | 'minimal_mono'
      | 'status_pill'
      | 'editorial_italic'
      | 'rotating_hints'
      | 'hidden'
    empty_greeting_animation?:
      | 'none'
      | 'breeze_shapeshift'
      | 'breeze_swarm'
      | 'breeze_blur_reveal'
      | 'breeze_blueprint'
      | 'breeze_resolve'
      | 'breeze_roll_reveal'
      | 'breeze_typewriter'
    empty_greeting_allow_agent?: boolean
    fabrickit_more_trigger_style?:
      | 'corner_dots'
      | 'minimal_pill'
      | 'soft_circle'
      | 'vertical_dots'
      | 'accent_chip'
      | 'icon_sliders'
      | 'icon_sparkles'
      | 'icon_command'
      | 'ascii_dots'
      | 'ascii_menu'
      | 'ascii_caret'
      | 'kaomoji_spark'
      | 'kaomoji_wink'
      | 'kaomoji_fox'
    fabrickit_more_menu_style?: 'clean_stack' | 'compact_cards' | 'segmented_drawer'
    prompt_attach_menu_style?:
      | 'minimal_icons'
      | 'workbench'
      | 'compact_rail'
      | 'command_sheet'
      | 'floating_cards'
    prompt_attach_menu_show_uploads?: boolean
    prompt_attach_menu_show_workspace?: boolean
    prompt_attach_menu_show_context?: boolean
    empty_greeting_show_name?: boolean
    empty_greeting_name?: string
    empty_greeting_title?: string
    empty_greeting_subtitle?: string
    background_skin?:
      | 'none'
      | 'rb_gradient_ascii'
      | 'rb_topography'
      | 'rb_light_tunnel'
      | 'rb_scanner'
      | 'rb_antigravity'
      | 'rb_pixel_blast'
      | 'rb_color_bends'
      | 'rb_particles'
      | 'rb_pixel_snow'
      | 'rb_lightning'
      | 'rb_galaxy'
      | 'rb_dither'
      | 'rb_letter_glitch'
      | 'breeze_waves'
      | 'breeze_lagoon'
      | 'breeze_smoke'
      | 'breeze_silk'
      | 'breeze_sky'
      | 'breeze_afterglow'
      | 'custom_image'
    background_image_url?: string
    background_opacity?: number
    background_blur_px?: number
    background_scrim?: number
    background_motion_speed?: 'calm' | 'slow' | 'normal' | 'paused'
    starter_suggestions_mode?: 'smart_resume' | 'workspace_defaults'
    prompt_attach_icon?: 'paperclip' | 'plus' | 'folder_plus' | 'upload' | 'at_sign' | 'file_plus'
    chatcn_send_button_icon?:
      | 'arrow_up'
      | 'send_plane'
      | 'corner_return'
      | 'chevron_up'
      | 'sparkles'
      | 'bolt'
      | 'rocket'
      | 'wand'
      | 'ascii_arrow'
      | 'ascii_go'
      | 'ascii_return'
      | 'ascii_exec'
      | 'kaomoji_send'
      | 'kaomoji_go'
      | 'kaomoji_star'
    worked_for_thoughts_style?: 'card' | 'minimal' | 'pill' | 'accent_rail' | 'glass'
    worked_for_activity_style?:
      | 'card'
      | 'beui_ran_tools'
      | 'kokonut_used_tools'
      | 'chatcn_trace_group'
      | 'shadcn_trace'
      | 'aui_tool_timeline'
      | 'aui_run_activity'
      | 'minimal'
      | 'pill'
      | 'accent_rail'
      | 'glass'
    worked_for_show_duration?: boolean
    worked_for_show_summary?: boolean
    worked_for_default_open?: boolean
    chatcn_show_attach_button?: boolean
    chatcn_show_model_picker?: boolean
    chatcn_thinking_show_loader?: boolean
    chatcn_thinking_loader_style?:
      | 'matrix_adaptive'
      | 'matrix_scan'
      | 'matrix_twinkle'
      | 'matrix_orbit'
      | 'matrix_pulse'
      | 'beui_progress'
      | 'zenko_themed_icon'
      | 'rareui_animated_icon'
      | 'knowns_agent_loader'
      | 'dissolve_thinking_orb'
      | 'phase_icon_pulse'
      | 'aicss_orb'
      | 'libraries_thinking_orb'
      | 'halaska_orb'
      | 'chatcn_motif'
      | 'orbital_ring'
      | 'easeui_pixel_loader'
      | 'aui_loading_dots'
      | 'aui_loading_squares'
      | 'beui_pro_thinking'
      | 'kokonut_loading'
      | 'bar_indeterminate'
      | 'bar_pulse'
      | 'bar_segmented'
      | 'beui_dot_matrix'
      | 'beui_bars'
      | 'beui_dots'
      | 'beui_helix'
      | 'beui_spinner'
      | 'none'
    chatcn_matrix_rounded?: boolean
    chatcn_thinking_loader_speed?: 'fast' | 'normal' | 'calm'
    chatcn_thinking_loader_dot_tone?:
      | 'theme_accent'
      | 'foreground'
      | 'muted'
      | 'dual_contrast'
      | 'emerald'
      | 'cyan'
      | 'amber'
      | 'custom'
    chatcn_thinking_loader_active_color?: string
    chatcn_thinking_loader_base_color?: string
    chatcn_run_status_show_icon?: boolean
    chatcn_run_status_show_timer?: boolean
    chatcn_run_status_show_loader?: boolean
    composer_menu_animation?:
      | 'transitions_dropdown'
      | 'spring_pop'
      | 'blur_rise'
      | 'gooey_morph'
      | 'slide_glide'
      | 'unfold_clip'
      | 'instant'
    composer_menu_density?: 'compact' | 'comfortable'
    chatcn_mode_switcher_variant?: 'menu_chips' | 'exclusive' | 'pills'
    chatcn_inline_code_variant?: 'pill' | 'accent' | 'accent_solid' | 'outline_chip' | 'plain'
    chatcn_table_variant?:
      | 'default'
      | 'aui_data_table'
      | 'halaska_table'
      | 'uistacks_streaming_table'
      | 'easeui_table'
      | 'striped'
      | 'bordered'
    chatcn_snippet_variant?: 'chatcn' | 'aimran_copy_command' | 'halaska_copy_input' | 'ai_elements_snippet'
    chatcn_changed_files_variant?: 'card' | 'beui_file_tree' | 'aui_file_tree' | 'plain' | 'ai_elements_file_tree'
    chatcn_test_results_variant?: 'chatcn' | 'ai_elements_tests' | 'compact'
    chatcn_stack_trace_variant?: 'card' | 'compact' | 'ai_elements_stack'
    chatcn_plan_variant?:
      | 'chatcn'
      | 'aui_agent_plan'
      | 'kokonut_plan'
      | 'uistacks_plan_card'
      | 'ai_elements_plan'
      | 'kobra_plan_card'
    chatcn_task_variant?: 'chatcn' | 'ai_elements_task'
    chatcn_checkpoint_variant?: 'chatcn' | 'uistacks_restore_points' | 'ai_elements_checkpoint' | 'compact_button'
    chatcn_commit_variant?: 'chatcn' | 'ai_elements_commit'
    chatcn_questionnaire_variant?:
      | 'minimal_clean'
      | 'minimal_hairline'
      | 'minimal_rail'
      | 'minimal_sheet'
      | 'minimal_pills'
      | 'minimal_terminal'
      | 'drawer_option_clean'
      | 'drawer_option_list'
      | 'drawer_wizard_step'
      | 'card'
      | 'beui_approval_card'
      | 'aui_option_list'
      | 'aui_question_flow'
      | 'shadcn_questionnaire'
      | 'uistacks_clarifying_question'
      | 'beui_pro_questionnaire'
      | 'kobra_question_card'
      | 'compact'
    chatcn_research_variant?: 'card' | 'plain' | 'ai_elements_cot'
    chatcn_retrieved_chunks_variant?: 'score' | 'aui_retrieval_chunks' | 'rank' | 'compact'
    chatcn_follow_ups_variant?: 'list' | 'chips' | 'ai_elements_suggestions'
    chatcn_confirmation_variant?: 'chatcn' | 'ai_elements_confirmation'
    chatcn_background_run_variant?: 'card' | 'row' | 'ai_elements_queue'
    chatcn_generation_stats_variant?: 'panel' | 'inline' | 'popover'
    ai_elements_artifact_variant?: 'card' | 'compact'
    ai_elements_file_tree_variant?: 'expanded' | 'beui_file_tree' | 'compact'
    ai_elements_inspector_variant?: 'schema' | 'env' | 'package'
    show_assistant_header?: boolean
    show_header_timestamp?: boolean
    turn_meta_model_position?: 'top' | 'bottom' | 'both' | 'hidden'
    turn_meta_show_tokens?: boolean
    turn_meta_show_cached?: boolean
    turn_meta_show_cost?: boolean
    turn_meta_show_duration?: boolean
    turn_meta_show_timestamp?: boolean
    show_agent_avatar?: boolean
    show_user_avatar?: boolean
    uistacks_connectors_variant?: 'uistacks_strip' | 'compact_dots' | 'minimal_count' | 'hidden'
    chatcn_show_connectors_strip?: boolean
    uistacks_review_stack_variant?: 'stacked' | 'compact_list'
    uistacks_redacted_mode?: 'blur' | 'blocks' | 'pill'
    uistacks_chat_search_variant?: 'floating' | 'inline_bar'
    chatcn_show_chat_search?: boolean
    uistacks_prompt_attachments_style?: 'strip' | 'compact'
    uistacks_mention_prompt_style?: 'pills' | 'inline_menu'
    agent_message_layout?: 'flat' | 'subtle_surface' | 'hairline_card' | 'accent_rail' | 'beui_message' | 'beui_bubble'
    context_meter_menu_style?:
      | 'detailed_breakdown'
      | 'compact_bars'
      | 'minimal_summary'
      | 'kokonut_dithered'
      | 'aui_breakdown'
      | 'ai_elements_panel'
      | 'beui_segmented'
      | 'uiarc_arc_panel'
      | 'reactbits_context_meter'
      | 'orbui_context_meter'
    composer_loader_style?:
      | 'none'
      | 'boardui_composer_loader'
      | 'libraries_border_beam'
      | 'conic_sweep'
      | 'dual_comet'
      | 'pulse_halo'
      | 'dashed_marching'
      | 'shimmer_top_bar'
    composer_loader_color_tone?:
      | 'theme_accent'
      | 'iridescent'
      | 'vermilion_ember'
      | 'ocean'
      | 'sunset'
      | 'emerald'
      | 'mono'
      | 'custom'
    composer_loader_color_primary?: string
    composer_loader_color_secondary?: string
    composer_loader_speed?: 'fast' | 'normal' | 'calm'
    composer_loader_strength?: number
    thinking_orb_state?:
      | 'auto'
      | 'working'
      | 'searching'
      | 'solving'
      | 'listening'
      | 'connecting'
      | 'weaving'
      | 'composing'
      | 'breathing'
      | 'shaping'
    send_button_effect?: 'default' | 'libraries_metal_fx'
    inline_chip_style?: 'chatcn' | 'boardui_chip'
    agent_tree_rail_color_tone?:
      | 'theme_border'
      | 'theme_accent'
      | 'foreground'
      | 'muted'
      | 'emerald'
      | 'cyan'
      | 'amber'
      | 'custom'
    agent_tree_rail_color?: string
    chatcn_tool_bash_variant?:
      | 'chatcn'
      | 'aui_terminal_block'
      | 'aui_code_runner'
      | 'kokonut_terminal'
      | 'aimran_copy_command'
    chatcn_tool_code_exec_variant?: 'chatcn' | 'chatcn_card' | 'aui_code_runner'
    chatcn_tool_file_read_variant?: 'code_gutter' | 'compact_lines' | 'framed_surface' | 'plain_raw'
    chatcn_tool_search_code_variant?: 'grouped_matches' | 'compact_list' | 'framed_cards' | 'plain_raw'
    chatcn_tool_browser_variant?: 'timeline_viewport' | 'compact_steps' | 'framed_viewport' | 'plain_raw'
    chatcn_tool_fallback_variant?: 'structured_fields' | 'compact_kv' | 'framed_io' | 'plain_raw'
    chatcn_reasoning_stream_style?:
      | 'transitions_reasoning'
      | 'beui_agent_activity'
      | 'aicss_thinking_reasoning'
      | 'accent_rail_scroll'
      | 'terminal_monologue'
    chatcn_tool_web_search_variant?:
      | 'chatcn'
      | 'aui_web_search'
      | 'rareui_web_search'
      | 'uistacks_web_search'
    chatcn_memory_chip_variant?:
      | 'chatcn'
      | 'aui_memory_chips'
      | 'beui_animated_badge'
      | 'pill_glow'
      | 'minimal_outline'
      | 'segmented_tag'
    chatcn_error_state_variant?:
      | 'drawer_recovery_bar'
      | 'drawer_diagnostic'
      | 'drawer_minimal_strip'
      | 'drawer_accent_rail'
      | 'beui_alert'
      | 'aui_error_state'
      | 'rate_limit_inline'
      | 'rate_limit_docked'
      | 'easeui_alert'
      | 'compact_bar'
      | 'aui_stopped_run'
    show_skill_badges?: boolean
    show_graph_badges?: boolean
    show_vault_badges?: boolean
    chatcn_show_changed_files?: boolean
    chatcn_show_brainstorm_cards?: boolean
    chatcn_show_orchestrator_strip?: boolean
    link_hover_style?:
      | 'zenko_underline'
      | 'skiper40_bracket'
      | 'skiper40_arrow_shift'
      | 'skiper40_highlight_fill'
      | 'slide'
      | 'double'
      | 'grow'
      | 'strike'
      | 'fade'
      | 'pulse'
      | 'swap'
      | 'sweep'
      | 'bounce'
      | 'arc'
      | 'scribble'
    chat_checkbox_style?: 'beui_checkbox' | 'native_crisp' | 'rounded_pill'
    chat_scrollbar_style?: 'accent_thin' | 'muted_thin' | 'minimal' | 'beui_message_scroller'
    chat_scrollbar_side?: 'right' | 'left'
    chat_scrollbar_width_px?: number
    chat_scroll_indicator?:
      | 'none'
      | 'heroui_scroll_shadow'
      | 'skiper41_progressive_blur'
      | 'skiper87_fade'
      | 'skiper89_bar'
      | 'skiper94_ring'
      | 'skiper87_and_89'
      | 'beui_smooth_scroll'
      | 'beui_scroll_reveal'
    chat_tooltip_style?: 'accent_edge' | 'solid_ink' | 'soft_card' | 'minimal_mono' | 'skiper43_vercel' | 'shadcn_tooltip'
    chat_tooltip_shape?: 'pill' | 'rounded' | 'sharp'
    chat_tooltip_motion?: 'spring' | 'snappy' | 'fade'
    chat_show_hover_hints?: boolean
    chat_popover_style?: 'gooey' | 'beui_popover' | 'beui_popover_morph' | 'crisp'
    vertical_stream_style?: 'transitions_reasoning' | 'beui_agent_activity' | 'aicss_scroll'
    activity_badges_position?: 'in_header' | 'under_header' | 'below_footer' | 'above_footer' | 'hidden'
    show_workflow_badges?: boolean
    chatcn_system_notice_variant?: 'chatcn' | 'beui_alert'
    chatcn_safety_notice_variant?: 'chatcn' | 'beui_alert'
    chatcn_agent_notification_variant?: 'chatcn' | 'beui_animated_toast_stack'
    composer_cursor_style?: 'native' | 'skiper106_smooth' | 'block_glide' | 'underline_glide' | 'beam_pulse'
    composer_cursor_speed?: 'snappy' | 'smooth' | 'elastic'
    composer_input_animation?: 'none' | 'skiper106_focus' | 'keystroke_bloom' | 'placeholder_slide'
    composer_focus_style?:
      | 'accent_border'
      | 'glow_halo'
      | 'breathe_ring'
      | 'lift_elevate'
      | 'sweep_border'
      | 'conic_orbit'
      | 'top_accent_bar'
      | 'corner_brackets'
      | 'boardui_composer_loader'
      | 'libraries_border_beam'
      | 'conic_sweep'
      | 'dual_comet'
      | 'pulse_halo'
      | 'dashed_marching'
      | 'shimmer_top_bar'
      | 'none'
    composer_focus_color?:
      | 'theme_accent'
      | 'border_strong'
      | 'foreground'
      | 'iridescent'
      | 'vermilion_ember'
      | 'ocean'
      | 'sunset'
      | 'emerald'
      | 'mono'
      | 'custom'
    composer_focus_custom_color?: string
    composer_focus_secondary_color?: string
    composer_focus_speed?: 'fast' | 'normal' | 'calm'
    composer_focus_gradient?: boolean
    composer_focus_glow?: boolean
    composer_focus_width_px?: number
    composer_focus_intensity?: 'subtle' | 'balanced' | 'vivid'
    composer_loader_gradient?: boolean
    composer_loader_glow?: boolean
    chatcn_sources_variant?:
      | 'chatcn_source_document'
      | 'beui_kit_citations'
      | 'ai_elements_sources'
      | 'uistacks_citation_row'
      | 'smoothui_sources'
      | 'kokonut_citations'
      | 'aicss_inline_citations'
    composer_backdrop_style?:
      | 'soft_blur_shadow'
      | 'deep_frosted_veil'
      | 'top_bottom_vignette'
      | 'crisp_shadow'
      | 'none'
    composer_backdrop_blur_px?: number
    composer_backdrop_shadow?: boolean
    composer_backdrop_shadow_density?: number
    composer_backdrop_top_height_px?: number
    chat_page_max_width_px?: number
    chatcn_streaming_caret_style?:
      | 'pulse_dot'
      | 'vertical_beam'
      | 'terminal_block'
      | 'accent_bar'
      | 'orb_spark'
      | 'underscore_blink'
      | 'gradient_pill'
    chatcn_read_aloud_variant?: 'icon_button' | 'pill_player' | 'waveform_mini' | 'minimal_label'
    prompt_attach_variant?:
      | 'ghost_icon'
      | 'accent_soft'
      | 'soft_square'
      | 'outline_circle'
      | 'labeled_pill'
      | 'dashed_chip'
    prompt_permission_variant?:
      | 'chatcn_dropdown'
      | 'compact_pill'
      | 'outline_chip'
      | 'accent_badge'
      | 'glass_chip'
      | 'soft_pill'
      | 'minimal_dot'
      | 'icon_circle'
    chatcn_math_variant?: 'clean_block' | 'aui_math_block' | 'card_framed' | 'accent_rail' | 'centered_paper'
    chatcn_mermaid_variant?: 'card_toolbar' | 'clean_canvas' | 'blueprint_grid' | 'compact_frame'
    chatcn_json_viewer_variant?: 'tree_card' | 'compact_mono' | 'accent_gutter' | 'borderless_tree'
    chatcn_ansi_output_variant?: 'terminal_card' | 'minimal_console' | 'accent_header' | 'framed_log'
    chatcn_subagent_variant?:
      | 'drawer_worker_clean'
      | 'drawer_worker_mono'
      | 'drawer_worker_rows'
      | 'drawer_progress_bars'
      | 'drawer_timeline_rail'
      | 'drawer_compact_pills'
      | 'card'
      | 'compact_row'
      | 'timeline_rail'
      | 'status_pill'
    chatcn_handoff_variant?: 'card_banner' | 'arrow_pill' | 'timeline_step' | 'minimal_inline'
    composer_attachments_variant?: 'aui_composer_attachments' | 'chatcn_attachment' | 'chatcn_file_cards' | 'uistacks_attachments' | 'minimal_pills'
    composer_attachments_show_size?: boolean
    composer_autocomplete_enabled?: boolean
    composer_autocomplete_style?: 'muted_ghost' | 'italic_whisper' | 'accent_tint' | 'shimmer_hint' | 'underline_draft'
    composer_autocomplete_opacity?: number
    composer_autocomplete_hint?: 'tab_pill' | 'arrow_pill' | 'source_pill' | 'hidden'
    chatcn_show_voice_mic?: boolean
    prompt_voice_mic_variant?:
      | 'ghost_icon'
      | 'chatcn_dictation_button'
      | 'soft_pill'
      | 'accent_orb'
      | 'waveform_pill'
      | 'morph_voice_pill'
      | 'beui_voice_note'
      | 'composer_deck_recorder'
      | 'assistant_ui_composer_voice'
      | 'tweenly_ai_recorder'
      | 'breeze_murmur'
    prompt_voice_mic_animation?:
      | 'eq_bars'
      | 'ribbon_wave'
      | 'dot_matrix'
      | 'pulse_rings'
      | 'mirror_wave'
      | 'orbit_halo'
      | 'minimal_pulse'
    prompt_voice_mic_idle_icon?:
      | 'mic'
      | 'audio_lines'
      | 'waveform'
      | 'broadcast'
      | 'sparkle_mic'
      | 'record_dot'
    prompt_voice_mic_active_icon?:
      | 'rotating_square'
      | 'solid_square'
      | 'stop_circle'
      | 'pulsing_dot'
      | 'pause_bars'
      | 'check_done'
    prompt_voice_flow_style?: 'minimal_strip' | 'pulse_pill' | 'waveform_bar' | 'mono_hud'
    prompt_voice_mode_toggle?: boolean
    agent_phase_vocabulary?:
      | 'zenko_default'
      | 'atelier_craft'
      | 'systems_ops'
      | 'zen_minimal'
      | 'spark_playful'
      | 'custom'
    agent_phase_custom_words?: Record<string, string>
  }
  dashboard?: {
    layout: 'bento_grid' | 'editorial_stack' | 'compact_ops'
    widget_kit?: 'echarts' | 'motion_brew' | 'hybrid'
    recap_style?: 'motion_brew_recap' | 'aimran_marker_highlight' | 'aimran_stretchtext'
    chart_theme: 'monochrome_accent' | 'soft_gradient' | 'crisp_outline'
    heatmap_shape: 'rounded' | 'square' | 'circle'
    heatmap_range: 'year' | 'half_year' | 'quarter'
    show_recap_card?: boolean
    show_quota_gauges?: boolean
    show_heatmap: boolean
    show_storage_vault: boolean
    show_api_keys?: boolean
    show_usage_meter?: boolean
    show_token_trends: boolean
    show_tools_table: boolean
    show_subagents_jobs: boolean
    show_logs: boolean
    show_faq?: boolean
  }
  browser?: BrowserOverlayConfig
  workspace_views?: {
    cron_card_style: 'uistacks_scheduled_task' | 'uistacks_run_schedule' | 'compact_list'
    agent_roster_style:
      | 'uistacks_agent_roster'
      | 'chatcn_subagent'
      | 'compact_cards'
      | 'minimal_rows'
    model_fallback_style: 'uistacks_model_fallback' | 'classic_input'
    mcp_servers_style: 'uistacks_mcp_servers' | 'compact_rows'
    agent_builder_style: 'uistacks_agent_builder' | 'compact_form'
  }
  knowledge_graph?: {
    graph_style?: 'universe' | 'flowchart' | 'obsidian' | 'neural_circuit'
    label_mode?: 'hover_connected' | 'hubs_only' | 'always' | 'none'
    default_layout: 'force' | 'radial' | 'cluster' | 'clusters'
    size_metric: 'degree' | 'pagerank' | 'centrality' | 'uniform'
    hud_style:
      | 'floating_cards'
      | 'floating_minimal'
      | 'minimal_strip'
      | 'compact_strip'
      | 'bordered_panel'
      | 'docked_toolbar'
    show_community_hulls: boolean
    show_arrows: boolean
    show_labels: boolean
    show_glow?: boolean
    show_particles?: boolean
    curved_links?: boolean
    show_space_field?: boolean
  }
}

export interface ChatUiPresetEntry {
  path: string
  value: string
}

export interface ChatUiPresetToggle {
  path: string
  value: boolean
}

export interface ChatUiStylePreset {
  id: string
  label: string
  tagline: string
  description: string
  agent_flow_pillar?: AgentFlowPillar | string
  execution_flow_mode: string
  chat_layout: string
  entries: ChatUiPresetEntry[]
  toggles: ChatUiPresetToggle[]
}

export interface StudioOption {
  value: string
  label: string
  hint: string
}

export interface StudioControl {
  path: string
  label: string
  description: string
  kind: 'cards' | 'toggle' | 'range' | 'text' | 'icon_overrides' | 'color' | 'surface_chrome'
  options: StudioOption[]
  min?: number | null
  max?: number | null
  step?: number | null
  unit: string
}

export interface StudioSubComponent {
  id: string
  group?: string
  label: string
  description: string
  preview: string
  controls: StudioControl[]
}

export interface StudioCategory {
  id: string
  label: string
  description: string
  preview: string
  sub_components: StudioSubComponent[]
}

export interface ToastNotificationsConfig {
  enabled: boolean
  turn_completed: boolean
  task_completed: boolean
  clarifications: boolean
  approvals: boolean
  skills_workflows: boolean
  memory_graph: boolean
  research_vault: boolean
  system_actions: boolean
  errors: boolean
}

export interface SettingsPageSchema {
  id: string
  label: string
  subtitle: string
  icon: string
  keywords: string[]
}

export interface SettingsGroupSchema {
  id: string
  label: string
  description: string
  pages: SettingsPageSchema[]
}

export interface UiCustomization {
  mode: 'dark' | 'light' | 'system'
  preset_id: string
  zenko_style_preset?: string
  colors: ColorTokens
  buttons: {
    style:
      | 'solid'
      | 'soft'
      | 'outline'
      | 'ghost'
      | 'glass'
      | 'glow'
      | 'tactile3d'
      | 'shimmer'
      | 'vengeance_liquid'
      | 'vengeance_animated'
      | 'libraries_metal_fx'
    shape: 'sharp' | 'rounded' | 'soft' | 'pill'
    size: 'compact' | 'default' | 'comfortable'
    motion: 'none' | 'subtle_lift' | 'scale_press' | 'magnetic_glow'
  }
  icons: {
    pack:
      | 'lucide'
      | 'pulsoicon'
      | 'iconsax'
      | 'hugeicons'
      | 'itshover'
      | 'tabler'
      | 'aicanvas'
      | 'humbleicons'
      | 'majesticons'
      | 'dooicons'
      | 'phosphor'
      | 'heroicons'
      | 'pixel'
    stroke_width: number
    style: 'outline' | 'duotone' | 'solid'
    size_px: number
    overrides: Record<string, string>
  }
  surface: {
    card_style:
      | 'minimal_top'
      | 'minimal_bottom'
      | 'borderless'
      | 'ghost_hairline'
      | 'flat'
      | 'bordered'
      | 'elevated'
      | 'glass'
      | 'spotlight'
    bg_pattern: 'clean' | 'dot_grid' | 'tech_grid' | 'ambient_glow'
    radius_px: number
    border_contrast: string
    card_border_style?:
      | 'inherit'
      | 'hairline'
      | 'crisp'
      | 'accent_top'
      | 'accent_left'
      | 'dashed'
      | 'none'
    card_bg_style?: 'inherit' | 'card' | 'surface' | 'elevated' | 'tinted' | 'transparent'
    scrollbar_style?: 'accent_thin' | 'muted_thin' | 'minimal' | 'beui_message_scroller'
    scrollbar_width_px?: number
    scrollbar_thumb_height_px?: number
    scrollbar_horizontal_thumb_width_px?: number
    scrollbar_color?: 'theme_accent' | 'muted_neutral' | 'foreground' | 'border_strong' | 'custom'
    scrollbar_custom_color?: string
    scroll_indicator?:
      | 'none'
      | 'heroui_scroll_shadow'
      | 'skiper41_progressive_blur'
      | 'skiper87_fade'
      | 'skiper89_bar'
      | 'skiper94_ring'
      | 'skiper87_and_89'
      | 'beui_smooth_scroll'
      | 'beui_scroll_reveal'
    input_caret_style?:
      | 'skiper106_smooth'
      | 'chatcn_streaming_caret'
      | 'glow_beam'
      | 'terminal_block'
      | 'hollow_block'
      | 'underline_bar'
      | 'thick_pillar'
      | 'native_accent'
      | 'native_default'
    tabs_variant?: 'pill' | 'segment' | 'underline' | 'skiper96' | 'beui_tabs' | 'beui_expandable_tabs'
    accordion_style?: 'bouncy' | 'compact' | 'rareui_faq'
    alert_style?:
      | 'beui_alert'
      | 'kryptonite_alert'
      | 'knowns_alert'
      | 'chatcn_system_notice'
      | 'easeui_alert'
      | 'compact'
    command_palette_style?: 'default' | 'easeui_palette'
    toast_style?:
      | 'default'
      | 'tweenly_notification_feed'
      | 'kryptonite_toast'
      | 'rareui_toast'
      | 'spectrum_toast_stack'
      | 'shadcn_toast'
      | 'beui_toast_stack'
      | 'chatcn_agent_notification'
      | 'uistacks_memory_toast'
      | 'easeui_toast'
      | 'minimal_pill'
      | 'accent_bar'
      | 'glass_toast'
    toast_position?:
      | 'top_center'
      | 'top_right'
      | 'top_left'
      | 'bottom_center'
      | 'bottom_right'
      | 'bottom_left'
    link_hover_style?:
      | 'zenko_underline'
      | 'skiper40_bracket'
      | 'skiper40_arrow_shift'
      | 'skiper40_highlight_fill'
      | 'slide'
      | 'double'
      | 'grow'
      | 'strike'
      | 'fade'
      | 'pulse'
      | 'swap'
      | 'sweep'
      | 'bounce'
      | 'arc'
      | 'scribble'
    modal_style?: 'center_morph' | 'scale'
    popover_style?: 'gooey' | 'crisp' | 'beui_popover' | 'beui_popover_morph'
    menu_open_animation?:
      | 'transitions_dropdown'
      | 'spring_pop'
      | 'blur_rise'
      | 'gooey_morph'
      | 'slide_glide'
      | 'unfold_clip'
      | 'instant'
    element_chrome?: 'borderless' | 'minimal' | 'bordered'
    table_style?:
      | 'borderless'
      | 'chatcn_table'
      | 'uistacks_streaming_table'
      | 'minimal'
      | 'striped'
      | 'bordered'
      | 'easeui_table'
    tooltip_style?:
      | 'accent_edge'
      | 'shadcn_tooltip'
      | 'chatcn_tooltip'
      | 'kobra_hover_card'
      | 'skiper101_arrow'
      | 'skiper43_vercel'
      | 'skecher_gooey'
      | 'minimal_glass'
      | 'solid_contrast'
      | 'accent_solid'
      | 'quiet_matte'
    tooltip_shape?: 'pill' | 'rounded' | 'sharp'
    tooltip_motion?: 'spring' | 'fade' | 'instant'
    show_hover_hints?: boolean
    badge_style?: 'beui_animated_badge' | 'boardui_chip' | 'libraries_metal_fx' | 'minimal_pill' | 'accent_outline'
    checkbox_style?: 'beui_checkbox' | 'native_crisp' | 'rounded_pill'
  }
  typography: {
    ui_font: string
    mono_font: string
    base_size_px: number
    custom_ui_font?: string
    custom_mono_font?: string
  }
  layout: {
    density: 'compact' | 'balanced' | 'spacious'
    sidebar_mode: 'fixed' | 'icon_rail' | 'floating_dock'
    chat_layout:
      | 'editorial'
      | 'chatcn_conversation'
      | 'bubble_split'
      | 'terminal_stream'
      | 'uistacks_ai_column'
    show_inspector: boolean
    app_zoom_percent?: number
    chat_zoom_percent?: number
  }
  motion: {
    preset: 'snappy' | 'fluid_spring' | 'reduced' | 'instant'
    orb_style: AgentAvatarStyle
    theme_transition?:
      | 'circle-blur'
      | 'greatui_blur_fade'
      | 'greatui_circular_reveal'
      | 'greatui_swipe'
      | 'circle'
      | 'skiper26_bottom_up'
      | 'skiper26_top_down'
      | 'skiper26_diagonal'
      | 'rectangle'
      | 'blinds'
    theme_toggle_icon?:
      | 'default'
      | 'knowns_theme_toggle'
      | 'skiper4_eclipse'
      | 'skiper4_rays'
      | 'skiper4_horizon'
      | 'skiper4_classic_fill'
      | 'skiper4_minimal_dot'
    smooth_scroll?: boolean
  }
  widgets: {
    show_thinking: boolean
    show_cost_badges: boolean
    show_timestamps: boolean
    show_line_numbers: boolean
    show_shortcut_hints: boolean
  }
  components: ComponentSlots
}

export interface UiProfile {
  id: string
  name: string
  is_active: boolean
  config: UiCustomization
  updated_at: string
}

export interface ThemeSwatch {
  bg: string
  surface: string
  card: string
  border: string
  fg: string
  muted: string
  primary: string
  primary_fg: string
}

export interface ThemePresetMeta {
  id: string
  label: string
  author?: string
  dark: ThemeSwatch
  light: ThemeSwatch
}

export interface ModelInfo {
  id: string
  name: string
  context_length?: number | null
  max_output_tokens?: number | null
  prompt_price_per_m?: number | null
  completion_price_per_m?: number | null
  is_free: boolean
  supports_tools: boolean
  supports_reasoning: boolean
  source?: string
}

export interface GatewayPeer {
  channel: string
  peer_id: string
  username?: string | null
  display_name?: string | null
  role: 'owner' | 'trusted' | 'readonly'
  paired_at: string
}

export interface PairingCode {
  code: string
  channel: string
  role: string
  expires_at: string
}

export type SkillSource = 'builtin' | 'global' | 'workspace'
export type SkillContextMode = 'inline' | 'fork'

export interface SkillDoc {
  slug: string
  name: string
  description: string
  content: string
  enabled: boolean
  status?: 'active' | 'draft'
  author?: 'user' | 'agent' | 'dream' | 'builtin'
  source?: SkillSource
  triggers?: string[]
  allowed_tools?: string[]
  paths?: string[]
  context_mode?: SkillContextMode
  token_estimate: number
  subfiles?: string[]
  source_dir?: string | null
  file_path?: string | null
}

export interface SkillCrudOperation {
  slug: string
  name: string
  action: string
  status: 'active' | 'draft' | 'deleted'
  enabled: boolean
  author: string
  source?: SkillSource
  subfile?: string | null
  snapshot_id?: string | null
  diff?: string | null
  triggers?: string[]
  allowed_tools?: string[]
  token_estimate: number
  lint_warnings?: string[]
  timestamp?: string
}

export type SkillHealthStatus = 'healthy' | 'low_adoption' | 'high_friction' | 'regressed' | 'unused'

export interface SkillTelemetryRecord {
  slug: string
  recommended_count: number
  loaded_count: number
  turns_succeeded: number
  turns_with_retries: number
  total_tool_errors: number
  adoption_rate: number
  friction_rate: number
  health: SkillHealthStatus
  baseline_friction_rate?: number | null
  post_patch_loads?: number
  post_patch_retries?: number
  patched_at?: string | null
  last_recommended_at?: string | null
  last_loaded_at?: string | null
  updated_at: string
}

export interface SkillLintFinding {
  slug: string
  severity: 'warning' | 'error'
  code: string
  message: string
}

export interface SkillPatchProposal {
  id: string
  slug: string
  reason: string
  old_text: string
  new_text: string
  diff_preview: string
  author: 'user' | 'agent' | 'dream' | 'builtin'
  status: 'pending' | 'applied' | 'dismissed'
  source_session_ids?: string[]
  created_at: string
  updated_at: string
}

export interface SkillHealthReport {
  telemetry: SkillTelemetryRecord[]
  lint: SkillLintFinding[]
  patch_proposals: SkillPatchProposal[]
}

export interface SkillVersionSnapshot {
  id: string
  slug: string
  reason: string
  bytes: number
  created_at: string
}

export type GoalLoopStatus =
  | 'active'
  | 'paused'
  | 'succeeded'
  | 'failed'
  | 'budget_exhausted'
  | 'stalled'

export interface GoalLoopRecord {
  id: string
  name: string
  session_id: string
  workspace_dir: string
  goal_text: string
  verify_cmd: string[]
  interval_secs: number
  max_iterations: number
  max_budget_usd: number
  max_consecutive_stalls: number
  checkpoint_each_iter: boolean
  auto_rewind_on_stall: boolean
  model?: string | null
  notify_channel: string
  status: GoalLoopStatus
  iterations_done: number
  consecutive_stalls: number
  cost_spent_usd: number
  last_verify_exit?: number | null
  last_verify_output?: string | null
  next_run_at?: string | null
  created_at: string
  updated_at: string
}

export interface GoalLoopRun {
  id: string
  goal_id: string
  iteration: number
  checkpoint_id?: string | null
  verify_exit_code: number
  verify_output_excerpt: string
  verify_hash: string
  tokens_used: number
  cost_usd: number
  duration_ms: number
  outcome: string
  reward: number
  created_at: string
}

export interface WebhookRuleConfig {
  id: string
  enabled: boolean
  source: string
  match_pointer?: string | null
  match_values: string[]
  prompt_template: string
  session_key?: string | null
  workspace_dir?: string | null
  model?: string | null
  goal_loop_id?: string | null
  cooldown_secs: number
  max_per_hour: number
}

export interface WorkspaceWatcherConfig {
  id: string
  enabled: boolean
  path: string
  glob: string
  poll_interval_secs: number
  debounce_secs: number
  cooldown_secs: number
  max_per_hour: number
  action: 'prompt' | 'script' | 'goal_loop'
  prompt: string
  goal_loop_id?: string | null
  script_path?: string | null
  model?: string | null
}

export interface TriggerStatusEntry {
  id: string
  kind: string
  enabled: boolean
  target: string
  fires_last_hour: number
  max_per_hour: number
  cooldown_secs: number
  last_fired_at?: string | null
  detail: string
}

export interface WorkspaceSnapshot {
  soul_md: string
  user_md: string
  memory_md: string
  project_memory_md?: string
  zenko_md: string
  skills: SkillDoc[]
  repo_rules_loaded?: string[]
  tier1_tokens?: number
  tier1_hash?: string
  tier2_tokens?: number
  total_tokens_estimate: number
}

export type ConciseMode = 'off' | 'lite' | 'full' | 'ultra'

export interface ConciseModeDescriptor {
  mode: ConciseMode
  id: ConciseMode
  label: string
  description: string
  target_reduction_pct: number
  directive: string
}

export type ZMode = 'lite' | 'balanced' | 'high' | 'ultra'

export interface ZModeDescriptor {
  mode: ZMode
  id: ZMode
  label: string
  tagline: string
  description: string
  concise_mode: ConciseMode
  minimalism_mode: CodeMinimalismMode
  auto_bloat_hint: boolean
  read_less: boolean
  read_less_min_bytes: number
  microcompact_trigger_ratio: number
  compaction_trigger_ratio: number
  auto_micro_skills: boolean
  auto_tool_prune: boolean
  tool_prune_min_prompts: number
  tool_prune_min_sessions: number
  p90_loop_guard: boolean
  p90_multiplier: number
}

export interface FavoriteModelEntry {
  provider_id: string
  model_id: string
  label?: string
}

export interface ContextBreakdown {
  session_id: string
  model: string
  context_window: number
  total_tokens: number
  utilization_pct: number
  tier1_tokens: number
  tier1_hash: string
  tier2_tokens: number
  repo_rules_loaded: string[]
  tool_schema_tokens: number
  eager_tools_count: number
  deferred_active_count: number
  deferred_available_count: number
  history_tokens: number
  microcompacted_tools_count: number
  microcompacted_tokens_saved: number
  active_checkpoint_id?: string | null
  checkpoints_count: number
  spilled_artifacts_count: number
  cache_hit_pct: number
  has_conversation_events?: boolean
  last_turn_context_tokens?: number
  zmode?: ZMode
  zmode_customized?: boolean
  concise_mode?: ConciseMode
  auto_clarity?: boolean
  read_less_enabled?: boolean
  read_less_calls_compressed?: number
  read_less_bytes_saved?: number
  read_less_tokens_saved?: number
  economy_net_tokens_saved?: number
  economy_active_micro_skills?: number
  economy_pruned_tools_count?: number
  economy_p90_turn_calls?: number
  minimalism_mode?: CodeMinimalismMode
  economy_lines_added?: number
  economy_lines_deleted?: number
  cache_stability_warnings?: string[]
  scoped_rules_loaded?: string[]
  nested_repo_docs_count?: number
  project_brain_pages_count?: number
  microcompact_trigger_ratio?: number
  compaction_trigger_ratio?: number
  proactive_compaction_window?: number
}

export type CodeMinimalismMode = 'off' | 'lite' | 'full' | 'ultra'

export interface CodeMinimalismDescriptor {
  mode: CodeMinimalismMode
  id: CodeMinimalismMode
  label: string
  description: string
  directive: string
  bloat_hint_net_loc: number
  bloat_hint_new_files: number
}

export interface RepoCodeMetrics {
  repo_scope: string
  lines_added: number
  lines_deleted: number
  net_loc_delta: number
  turns_with_edits: number
  new_files_created: number
  bloat_hints_issued: number
  debt_markers_last_seen: number
  updated_at?: string | null
}

export interface DebtItem {
  path: string
  line: number
  marker: string
  text: string
}

export interface DebtScanReport {
  files_scanned: number
  total_found: number
  truncated: boolean
  items: DebtItem[]
}

export interface LargeFileFinding {
  path: string
  lines: number
}

export interface LongFunctionFinding {
  path: string
  line: number
  span_lines: number
  signature: string
}

export interface DuplicateSymbolFinding {
  symbol: string
  locations: string[]
}

export interface ThinWrapperFinding {
  path: string
  line: number
  span_lines: number
  kind: string
  name: string
}

export interface DormantDependencyFinding {
  manifest: string
  package: string
}

export interface OversizedHunkFinding {
  path: string
  start_line: number
  added_lines: number
}

export interface DoxDriftFinding {
  doc_path: string
  changed_files: string[]
  new_files_count: number
}

export interface DiffAuditReport {
  files_changed: string[]
  new_files: string[]
  lines_added: number
  lines_deleted: number
  net_loc_delta: number
  manifest_changes: string[]
  oversized_hunks: OversizedHunkFinding[]
  duplicate_symbols: DuplicateSymbolFinding[]
  dox_drift?: DoxDriftFinding[]
  findings: string[]
}

export interface SingleImplAbstractionFinding {
  path: string
  line: number
  kind: string
  name: string
  impl_count: number
}

export interface CommentBloatFinding {
  path: string
  comment_lines: number
  code_lines: number
  comment_ratio_pct: number
  longest_block_lines: number
  longest_block_line: number
}

export interface RepoAuditReport {
  files_scanned: number
  total_lines: number
  large_files: LargeFileFinding[]
  long_functions: LongFunctionFinding[]
  duplicate_symbols: DuplicateSymbolFinding[]
  thin_wrappers: ThinWrapperFinding[]
  single_impl_abstractions?: SingleImplAbstractionFinding[]
  comment_bloat?: CommentBloatFinding[]
  dormant_dependencies: DormantDependencyFinding[]
  debt_count: number
}

export interface MinimalismAuditPayload {
  diff: DiffAuditReport
  repo: RepoAuditReport
}

export interface EconomyConfig {
  enabled: boolean
  auto_micro_skills: boolean
  auto_tool_prune: boolean
  p90_loop_guard: boolean
  optional_fast_judge: boolean
  micro_skill_min_sessions: number
  tool_prune_min_prompts: number
  tool_prune_min_sessions: number
  tool_prune_reaudit_tasks: number
  p90_multiplier: number
  minimalism_mode: CodeMinimalismMode
  auto_bloat_hint: boolean
}

export interface RepoMicroSkill {
  id: string
  repo_scope: string
  signature: string
  fact: string
  failed_cmd: string
  fixed_cmd: string
  corroborations: number
  session_ids: string[]
  need_hits: number
  exposures: number
  contradictions: number
  status: 'candidate' | 'active' | 'retired'
  created_at: string
  updated_at: string
}

export interface RepoToolUsage {
  repo_scope: string
  tool_name: string
  call_count: number
  prompts_since_used: number
  sessions_observed: number
  estimated_schema_tokens: number
  pruned_to_deferred: boolean
  manually_pinned: boolean
  last_used_at?: string | null
  updated_at: string
}

export interface CommandSavingsStat {
  command_family: string
  calls: number
  tokens_saved: number
  raw_bypasses?: number
}

export interface MissedSavingsOpportunity {
  command_prefix: string
  calls: number
  total_bytes: number
  estimated_missed_tokens: number
  suggested_filter_toml: string
}

export interface CustomFilterTestFailure {
  filter_name: string
  test_name: string
  expected: string
  actual: string
}

export interface CustomFilterVerifyReport {
  file_path: string
  exists: boolean
  valid: boolean
  rule_count: number
  tests_passed: number
  tests_failed: number
  errors?: string[]
  test_failures?: CustomFilterTestFailure[]
}

export interface CustomFilterTrustStatus {
  project_file_path: string
  project_file_exists: boolean
  project_sha256?: string | null
  trusted: boolean
  trusted_sha256?: string | null
  rule_count: number
  user_rule_count: number
}

export interface EconomyLedgerSummary {
  repo_scope: string
  read_less_tokens_saved: number
  output_dedup_tokens_saved?: number
  output_dedup_hits?: number
  shunt_hits?: number
  shunt_tokens_saved?: number
  ccr_recoveries?: number
  raw_bypasses?: number
  tool_prune_tokens_saved: number
  micro_skill_injections: number
  loop_guard_interventions: number
  overhead_tokens: number
  net_tokens_saved: number
  estimated_usd_saved: number
  p90_turn_calls: number
  envelope_calls: number
  baseline_samples: number
  active_micro_skills: number
  candidate_micro_skills: number
  retired_micro_skills: number
  pruned_tools_count: number
  completed_tasks: number
}

export interface TokenEconomyReport {
  repo_scope: string
  config: EconomyConfig
  summary: EconomyLedgerSummary
  code_metrics?: RepoCodeMetrics
  by_command?: CommandSavingsStat[]
  filter_status?: CustomFilterTrustStatus
  minimalism_modes?: CodeMinimalismDescriptor[]
  micro_skills: RepoMicroSkill[]
  tool_usage: RepoToolUsage[]
  pruned_tools: string[]
  prune_candidates: string[]
}

export interface MemoryKindMeta {
  id: string
  label: string
  description: string
  half_life_days: number
}

export interface MemoryEntry {
  id: string
  scope: string
  kind: string
  title: string
  content: string
  salience?: number
  access_count?: number
  last_accessed_at?: string | null
  updated_at?: string | null
  source_session_id?: string | null
  archived?: boolean
  created_at: string
}

export interface ScoredMemoryHit {
  entry: MemoryEntry
  score: number
  stale_paths: string[]
}

export interface MemoryDocSnapshot {
  id: string
  doc_name: string
  reason: string
  bytes: number
  created_at: string
}

export interface DreamRunRecord {
  id: string
  trigger: string
  status: string
  model?: string | null
  sessions_scanned: number
  memories_added: number
  memories_merged: number
  memories_archived: number
  docs_patched: number
  skills_proposed?: number
  diff_preview?: string | null
  detail?: string | null
  started_at: string
  finished_at?: string | null
}

export interface DreamStatus {
  enabled: boolean
  running: boolean
  watermark_ts?: string | null
  last_run_ts?: string | null
  pending_sessions: number
  recent_runs: DreamRunRecord[]
}

export interface SessionSearchHit {
  session_id: string
  session_title: string
  channel: string
  workspace_dir?: string | null
  event_id: string
  role: string
  snippet: string
  rank: number
  created_at: string
}

export type ContextTier = 'l0' | 'l1' | 'l2'
export type ContextRetrieveMode = 'quick' | 'deep'

export interface ContextRelation {
  id: string
  from_uri: string
  to_uri: string
  kind: string
  reason: string
  weight: number
  created_at: string
}

export interface ContextChildEntry {
  uri: string
  title: string
  is_dir: boolean
  summary_l0: string
}

export interface ContextNodeView {
  uri: string
  stable_id?: string | null
  title: string
  root?: string | null
  is_dir: boolean
  tier: ContextTier
  summary_l0: string
  body: string
  children: ContextChildEntry[]
  relations: ContextRelation[]
  token_estimate: number
}

export interface ContextAlias {
  alias_uri: string
  canonical_uri: string
  reason: string
  created_at: string
}

export interface ContextManifestEntry {
  uri: string
  stable_id?: string | null
  root: string
  title: string
  summary_l0: string
  est_tokens: number
  relation_degree: number
  density_score: number
}

export interface ContextManifest {
  scope_uri: string
  focus?: string | null
  max_tokens: number
  used_tokens: number
  total_candidates: number
  included_count: number
  omitted_count: number
  entries: ContextManifestEntry[]
  rendered: string
}

export interface ContextOutcomeRecord {
  uri: string
  recalls: number
  turns_succeeded: number
  turns_with_friction: number
  total_tool_errors: number
  utility_score: number
  last_recalled_at?: string | null
  updated_at: string
}

export type WorkflowStageKind = 'deterministic' | 'agent_loop' | 'parallel_fan_out' | 'verify_gate'
export type WorkflowStatus = 'active' | 'draft' | 'archived'
export type WorkflowSource = 'builtin' | 'global' | 'workspace'

export interface WorkflowStage {
  id: string
  title: string
  kind: WorkflowStageKind
  depends_on?: string[]
  command?: string[]
  parallel_commands?: string[][]
  prompt?: string | null
  skill_slug?: string | null
  allowed_tools?: string[]
  max_iterations?: number | null
  model_tier?: 'fast' | 'lead' | 'plan' | 'advisor' | null
  on_fail_stage?: string | null
  max_retries?: number
}

export interface WorkflowSpec {
  slug: string
  stable_id?: string | null
  name: string
  description: string
  triggers?: string[]
  status: WorkflowStatus
  source: WorkflowSource
  author?: string
  auto_checkpoint?: boolean
  rollback_on_failure?: boolean
  stages: WorkflowStage[]
  updated_at?: string | null
}

export interface WorkflowTelemetry {
  slug: string
  total_runs: number
  passed_runs: number
  failed_runs: number
  total_retries: number
  avg_duration_ms: number
  pass_rate: number
  last_run_at?: string | null
  recommended_count?: number
  adopted_count?: number
  adoption_rate?: number
  last_recommended_at?: string | null
}

export interface WorkflowStageOutcome {
  stage_id: string
  kind: WorkflowStageKind
  succeeded: boolean
  attempts: number
  exit_code?: number | null
  duration_ms: number
  output_excerpt: string
}

export interface WorkflowVersionSnapshot {
  id: string
  slug: string
  created_at: string
  reason: string
  size_bytes: number
}

export interface WorkflowRunRecord {
  id: string
  workflow_slug: string
  session_id?: string | null
  workspace_dir: string
  goal_override?: string | null
  status: 'succeeded' | 'failed' | 'cancelled'
  total_retries: number
  duration_ms: number
  stage_outcomes: WorkflowStageOutcome[]
  checkpoint_id?: string | null
  resumed_from_run_id?: string | null
  summary?: string | null
  created_at: string
}

export interface RetrievalTrajectoryStep {
  scope_uri: string
  local_score: number
  propagated_score: number
  expanded: boolean
  children_scored: number
}

export interface RetrievedContextHit {
  uri: string
  title: string
  root: string
  local_score: number
  parent_score: number
  relation_boost: number
  final_score: number
  tier: ContextTier
  snippet: string
  matched_via: string
}

export interface HierarchicalRetrievalResult {
  query: string
  scope_uri: string
  mode: ContextRetrieveMode
  alpha: number
  hits: RetrievedContextHit[]
  trajectory: RetrievalTrajectoryStep[]
  pruned_scopes: string[]
  elapsed_ms: number
}

export interface MemoryConsolidationCluster {
  keep_id: string
  keep_title: string
  kind: string
  scope: string
  merged_ids: string[]
  lines_added: number
}

export interface MemoryConsolidationReport {
  scope: string
  dry_run: boolean
  scanned: number
  clusters_found: number
  entries_merged: number
  entries_archived: number
  clusters: MemoryConsolidationCluster[]
}

export interface CronJob {
  id: string
  name: string
  cron_expr: string
  kind: 'cron' | 'heartbeat' | 'script' | 'workflow'
  prompt: string
  script_path?: string | null
  workflow_slug?: string | null
  target_channel: string
  enabled: boolean
  next_run_at?: string | null
  last_run_at?: string | null
  last_status?: string | null
}

export interface LogCategoryMeta {
  id: string
  label: string
  file: string
  description: string
}

export interface LogEntry {
  timestamp: string
  level: string
  category?: string
  target: string
  session_id?: string | null
  turn_id?: string | null
  call_id?: string | null
  message: string
  payload?: Record<string, any> | null
}

export type ProviderTier = 'free_tier' | 'trial_credits' | 'local_free' | 'paid' | 'custom'

export interface ProviderDescriptor {
  id: string
  label: string
  description: string
  default_base_url: string
  metadata_keys: string[]
  requires_api_key: boolean
  uses_oauth?: boolean
  is_local_free?: boolean
  vault_secret_key: string
  supports_prompt_caching: boolean
  supports_sticky_routing: boolean
  supports_stream_options?: boolean
  supports_reasoning_effort?: boolean
  tier?: ProviderTier
  free_quota?: string
  signup_url?: string
  dialect: 'open_router' | 'mini_max' | 'open_ai_compat' | 'open_ai_responses'
}

export interface WebSearchProviderDescriptor {
  id: string
  label: string
  description: string
  requires_api_key: boolean
  vault_secret_key: string
}

export interface LspServerDescriptor {
  id: string
  label: string
  language_id: string
  command: string
  args: string[]
  extensions: string[]
  root_markers: string[]
}

export interface LspServerRuntimeStatus {
  server_id: string
  language_id: string
  workspace_root: string
  running: boolean
  open_documents: number
  cached_diagnostics_files: number
  last_used_at: string
}

export interface McpServerStatus {
  name: string
  transport: 'stdio' | 'http' | string
  enabled: boolean
  connected: boolean
  tool_count: number
  tools: string[]
  catalog_dirty?: boolean
  last_error?: string | null
  last_synced_at?: string | null
}

export type ReasoningEffort = 'low' | 'medium' | 'high' | 'max'

export interface ThinkingLevelDescriptor {
  id: string
  effort: ReasoningEffort | null
  label: string
  short_label: string
  tagline: string
  description: string
}

export interface VaultKeyEntry {
  slot: string
  label: string
  description: string
  category: 'provider' | 'search' | 'gateway' | 'custom'
  provider_id?: string | null
  configured: boolean
  active: boolean
  masked_preview?: string | null
}

export interface BootstrapResponse {
  authorized: boolean
  config?: any
  telemetry?: DaemonTelemetry
  sessions?: Session[]
  projects?: ChatProject[]
  project_icons?: StudioOption[]
  active_profile: UiProfile
  profiles?: UiProfile[]
  presets: ThemePresetMeta[]
  chat_ui_presets?: ChatUiStylePreset[]
  global_theme_schema?: StudioSubComponent[]
  studio_schema?: StudioCategory[]
  settings_schema?: SettingsGroupSchema[]
  execution_policy_options?: StudioOption[]
  browser_engine_options?: StudioOption[]
  browser_launch_mode_options?: StudioOption[]
  providers?: ProviderDescriptor[]
  cli_agents?: CliAgentStatus[]
  openai_codex_oauth?: OpenAiOAuthStatus
  local_runtime?: LocalRuntimeSnapshot
  concise_modes?: ConciseModeDescriptor[]
  zmodes?: ZModeDescriptor[]
  thinking_levels?: ThinkingLevelDescriptor[]
  zmode_customized?: boolean
  configured_providers?: Record<string, boolean>
  provider_key_previews?: Record<string, string>
  pending_approvals?: ApprovalRecord[]
  pending_clarifications?: ClarificationRecord[]
  has_provider_key?: boolean
  has_openrouter_key?: boolean
  has_telegram_token?: boolean
  has_brave_search_key?: boolean
  has_tavily_search_key?: boolean
  web_search_providers?: WebSearchProviderDescriptor[]
  mcp_servers?: McpServerStatus[]
  lsp_registry?: LspServerDescriptor[]
  lsp_active?: LspServerRuntimeStatus[]
  workspace_dir?: string
  hub_dir?: string
  hub_categories?: HubCategoryMeta[]
  task_kinds?: TaskKindMeta[]
  snapshot_tokens?: number
  skills_count?: number
  log_categories?: LogCategoryMeta[]
  log_counts?: Record<string, number>
  logs_dir?: string
  jobs?: BackgroundJob[]
  subagent_roles?: SubagentRoleDescriptor[]
  subagents?: SubagentRecord[]
}

export interface OpenAiOAuthStatus {
  connected: boolean
  account_email?: string | null
  account_name?: string | null
  preview?: string | null
  client_id_preview?: string | null
  expires_at?: number | null
  has_refresh_token: boolean
  pending_flow: boolean
  last_error?: string | null
}

export type LocalRuntimeStateKind =
  | 'stopped'
  | 'starting'
  | 'running'
  | 'attached'
  | 'stopping'
  | 'failed'

export interface LocalModelRuntimeConfig {
  id: string
  provider: string
  label: string
  model_id: string
  base_url: string
  command: string
  working_dir: string
  health_path: string
  startup_timeout_secs: number
  idle_unload_secs: number
  stop_on_switch: boolean
  env?: Record<string, string>
}

export interface LocalRuntimeSnapshot {
  status: LocalRuntimeStateKind
  active_entry_id?: string | null
  active_provider?: string | null
  active_label?: string | null
  active_base_url?: string | null
  resolved_model_id?: string | null
  pid?: number | null
  managed: boolean
  started_at?: string | null
  last_used_at?: string | null
  last_error?: string | null
  idle_unload_secs: number
  log_tail: string[]
  entries: LocalModelRuntimeConfig[]
}

export interface CliAgentStatus {
  id: string
  tool_name: string
  label: string
  provider_logo_id: string
  binary: string
  plan_label: string
  login_command: string
  install_hint: string
  installed: boolean
  binary_path?: string | null
}

export type ZPowersMode = 'off' | 'advisory' | 'guided' | 'strict'

export type ZPowersPhase =
  | 'idle'
  | 'recon'
  | 'spec'
  | 'plan'
  | 'execute'
  | 'debug'
  | 'verify'
  | 'review'
  | 'done'

export interface ZPowersReviewReceipt {
  number: number
  stage: 'spec' | 'quality'
  verdict: 'approved' | 'changes_requested' | 'blocked'
  summary: string
  file: string
  recorded_at: string
}

export interface ZPowersVerificationReceipt {
  command: string
  passed: boolean
  summary: string
  recorded_at: string
}

export interface ZPowersState {
  schema_version: number
  session_id: string
  phase: ZPowersPhase
  mode: ZPowersMode
  spec_recorded: boolean
  plan_recorded: boolean
  fast_track_reason?: string | null
  debug_strikes: number
  mutated_files: string[]
  last_verification?: ZPowersVerificationReceipt | null
  reviews: ZPowersReviewReceipt[]
  walkthrough_recorded: boolean
  updated_at: string
}

export interface ZPowersArtifactDoc {
  name: string
  rel_path: string
  bytes: number
  updated_at: string
  content?: string
}

export interface ZPowersSessionView {
  session_id: string
  workspace_rel_dir: string
  materialized: boolean
  state: ZPowersState
  docs: ZPowersArtifactDoc[]
}

export interface BrowserEngineDescriptor {
  id: string
  label: string
  category: string
  supports_gui: boolean
  supports_headless: boolean
  description: string
}

export interface BrowserBeamStyleDescriptor {
  id: string
  label: string
  family: string
  description: string
}

export interface BrowserBeamColorDescriptor {
  id: string
  label: string
  swatch: string
}

export interface BrowserCursorStyleDescriptor {
  id: string
  label: string
  shape: string
  body: string
  outline: string
  accent: string
}

export interface BrowserMenuPositionDescriptor {
  id: string
  label: string
}

export interface BrowserOverlayConfig {
  chrome_style?: string
  window_controls?: string
  beam_enabled: boolean
  beam_style: string
  beam_color_variant: string
  beam_strength: number
  cursor_enabled: boolean
  cursor_style: string
  cursor_size_px: number
  floating_menu_enabled: boolean
  floating_menu_position: string
  page_agent_hud: boolean
}

export interface BrowserStatusPayload {
  running: boolean
  backend?: string
  configured_backend?: string
  available_backends?: string[]
  mode: string
  tab_count: number
  suspended_tab_count?: number
  rss_mb?: number | null
  pss_mb?: number | null
  renderer_count?: number | null
  last_action?: string | null
  pending_dialog?: { dialog_type: string; message: string; url?: string } | null
  downloads_count?: number
  workspaces?: string[]
  tabs?: Array<{
    id: string
    index: number
    title: string
    url: string
    active: boolean
    workspace?: string
    isolated?: boolean
    suspended?: boolean
    playing_audio?: boolean
    last_action?: string | null
  }>
  binary_path?: string
  active_url?: string
}

export interface ResearchClaim {
  id: string
  statement: string
  source_urls: string[]
  confidence: number
  verified_at: string
  status: 'active' | 'superseded' | 'disputed'
  superseded_by?: string | null
}

export interface ResearchSourceRecord {
  canonical_url: string
  raw_url: string
  domain: string
  title: string
  source_tier: string
  value_score: number
  etag?: string | null
  last_modified?: string | null
  content_sha256?: string | null
  http_status?: number | null
  fetch_count: number
  fail_count: number
  citation_count: number
  pinned: boolean
  first_seen_at: string
  last_verified_at: string
  last_changed_at?: string | null
  archived: boolean
  role?: string | null
  freshness_score: number
  freshness_state: 'fresh' | 'aging' | 'stale'
}

export interface ResearchTopicRecord {
  id: string
  slug: string
  title: string
  category: string
  volatility: 'realtime' | 'fast_moving' | 'evolving' | 'evergreen'
  summary: string
  claims: ResearchClaim[]
  tags: string[]
  pinned: boolean
  value_score: number
  access_count: number
  revision_count: number
  last_verified_at: string
  created_at: string
  updated_at: string
  archived: boolean
  freshness_score: number
  freshness_state: 'fresh' | 'aging' | 'stale'
  source_count: number
}

export interface ResearchRevisionRecord {
  id: string
  topic_id: string
  revision_num: number
  trigger: string
  delta_summary: string
  added_urls: string[]
  changed_urls: string[]
  superseded_claims: string[]
  created_at: string
}

export interface ResearchTopicDetail {
  topic: ResearchTopicRecord
  sources: ResearchSourceRecord[]
  revisions: ResearchRevisionRecord[]
  dossier_path?: string | null
}

export interface ResearchVaultHit {
  topic_id: string
  slug: string
  title: string
  category: string
  volatility: string
  freshness_score: number
  freshness_state: 'fresh' | 'aging' | 'stale'
  last_verified_at: string
  summary: string
  matched_excerpt: string
  matched_urls: string[]
  score: number
  rrf_score: number
  value_score: number
  pinned: boolean
  claims_count: number
  sources_count: number
}

export interface ResearchVaultStats {
  topics_active: number
  topics_archived: number
  topics_pinned: number
  topics_fresh: number
  topics_aging: number
  topics_stale: number
  sources_active: number
  sources_pinned: number
  sources_dead: number
  chunks_total: number
  vectors_total: number
  revisions_total: number
}

export interface ResearchVaultConfig {
  enabled: boolean
  auto_stage_sources: boolean
  auto_stage_min_score: number
  dream_consolidation: boolean
  dream_refresh_pinned: boolean
  max_topics: number
  max_sources: number
}

export interface ResearchVolatilityDescriptor {
  id: 'realtime' | 'fast_moving' | 'evolving' | 'evergreen'
  label: string
  half_life_hours: number
  description: string
}

export interface ResearchRefreshReport {
  topic_slug: string
  refreshed_at: string
  checked_sources: number
  not_modified: number
  unchanged_hash: number
  updated_sources: number
  failed_sources: number
}

export interface ModelReliabilityRecord {
  provider_kind: string
  model_id: string
  task_kind: string
  turns_total: number
  turns_passed: number
  tool_calls: number
  tool_errors: number
  json_coercions: number
  adaptive_retries: number
  escalations: number
  pass_rate: number
  tool_error_rate: number
  coercion_rate: number
  reliability_score: number
  high_friction: boolean
  updated_at: string
}

export interface EvalSkillRegressionItem {
  slug: string
  health: string
  friction_rate: number
  baseline_friction_rate?: number | null
  delta?: number | null
  loaded_count: number
}

export interface EvalWorkflowDeltaItem {
  slug: string
  total_runs: number
  pass_rate: number
  recent_pass_rate: number
  delta: number
  avg_duration_ms: number
  total_retries: number
}

export type SkillOverlapRecommendation = 'distinct' | 'review_overlap' | 'merge_into_existing'

export interface SkillCatalogOverlapPair {
  slug_a: string
  slug_b: string
  similarity: number
  cosine_score: number
  shingle_score: number
  simhash_distance: number
  shared_terms: string[]
  recommendation: SkillOverlapRecommendation
}

export interface SkillIntraRedundancyHit {
  slug: string
  section_a: string
  section_b: string
  similarity: number
  shared_terms: string[]
}

export interface SkillOverlapReport {
  skills_analyzed: number
  catalog_overlaps: SkillCatalogOverlapPair[]
  intra_redundancies: SkillIntraRedundancyHit[]
  estimated_redundant_tokens: number
}

export type SkillLiftVerdict =
  | 'positive_lift'
  | 'neutral'
  | 'negative_lift'
  | 'insufficient_data'

export interface SkillFiveDimensionScore {
  correctness: number
  discoverability: number
  effectiveness: number
  efficiency: number
  security: number
  overall: number
}

export interface SkillLiftSummary {
  slug: string
  verdict: SkillLiftVerdict
  treatment_turns: number
  baseline_turns: number
  treatment_success_rate: number
  baseline_success_rate: number
  delta_success_rate: number
  delta_friction_rate: number
  delta_token_efficiency: number
  composite_lift: number
  dimensions: SkillFiveDimensionScore
  turn0_score_delta: number
}

export interface SkillTriggerReplayReport {
  slug: string
  passed: boolean
  true_positives: number
  false_positives: number
  false_negatives: number
  true_negatives: number
  precision: number
  recall: number
  f1: number
  missed_positive_prompts: string[]
  false_triggered_negative_prompts: string[]
}

export interface SelfImprovementEvalReport {
  generated_at: string
  workspace_dir: string
  elapsed_ms: number
  grade: 'healthy' | 'watch' | 'degraded' | string
  composite_score: number
  retrieval_top_k: number
  cases_evaluated: number
  retrieval_recall_at_k: number
  retrieval_mrr: number
  tracked_outcome_uris: number
  avg_context_utility: number
  low_utility_uris: number
  skills_evaluated: number
  regressed_skills: EvalSkillRegressionItem[]
  workflows_evaluated: number
  workflow_overall_pass_rate: number
  workflow_pass_rate_delta: number
  workflow_deltas: EvalWorkflowDeltaItem[]
  models_tracked: number
  high_friction_models: number
  avg_model_reliability: number
  recommendations: string[]
  skill_overlap?: SkillOverlapReport | null
  skill_lift_summaries?: SkillLiftSummary[]
  trigger_replay_reports?: SkillTriggerReplayReport[]
}

export interface HostToolchain {
  name: string
  category: string
  path: string
}

export interface HostProfile {
  os: string
  distro: string
  kernel: string
  arch: string
  desktop_env: string
  display_server: string
  audio_stack: string
  shell: string
  package_manager: string
  cpu_cores: number
  total_ram_mb: number
  gpu_summary: string
  clipboard_tool: string
  media_controller: string
  toolchains: HostToolchain[]
  probed_at: string
}

export interface HostApp {
  id: string
  name: string
  category: string
  exec_argv: string[]
  mime_types: string[]
  description?: string
  keywords?: string[]
  companion_clis?: string[]
  is_gui: boolean
  is_default: boolean
  pinned: boolean
  source: string
  use_count: number
  verified: boolean
  verified_at: string
}

export interface HostDirBookmark {
  alias: string
  path: string
  category: string
  tags: string[]
  trust_tier: 'read_only' | 'read_write' | 'ask_before_write' | string
  source: 'xdg' | 'user' | 'learned' | 'workspace' | string
  description: string
  use_count: number
  exists: boolean
  verified_at: string
}

export interface HostAppPattern {
  intent_key: string
  label: string
  target_kind: string
  app_id: string
  dir_alias?: string | null
  command_template: string[]
  notes?: string
  detach_gui: boolean
  success_count: number
  fail_count: number
  last_used_at: string
}

export interface HostSnapshot {
  profile: HostProfile | null
  apps: HostApp[]
  dirs: HostDirBookmark[]
  patterns: HostAppPattern[]
  total_apps: number
  total_dirs: number
  total_patterns: number
}

export type AuditSeverity = 'critical' | 'high' | 'medium' | 'low' | 'info'

export type AuditCategory =
  | 'policy'
  | 'secrets'
  | 'network'
  | 'mcp'
  | 'hooks'
  | 'skills'
  | 'prompts'
  | 'workspace'

export interface AuditFinding {
  id: string
  category: AuditCategory
  severity: AuditSeverity
  title: string
  detail: string
  location: string
  remediation: string
}

export interface AuditCategoryScore {
  category: AuditCategory
  label: string
  score: number
  checks_run: number
  findings_count: number
  highest_severity?: AuditSeverity | null
}

export interface HarnessAuditReport {
  generated_at: string
  workspace_dir: string
  config_path: string
  elapsed_ms: number
  score: number
  grade: string
  checks_run: number
  critical_count: number
  high_count: number
  medium_count: number
  low_count: number
  info_count: number
  categories: AuditCategoryScore[]
  findings: AuditFinding[]
  passed_checks: string[]
}

export type HookProfile = 'minimal' | 'standard' | 'strict'

export interface BuiltinHookRuntimeStatus {
  id: string
  event: string
  min_profile: HookProfile
  blocking: boolean
  active: boolean
  disabled: boolean
  label: string
  description: string
}

export interface HookProfileStatus {
  configured_profile: HookProfile
  effective_profile: HookProfile
  env_profile_override?: HookProfile | null
  disabled_hooks: string[]
  env_disabled_hooks: string[]
  builtin_hooks: BuiltinHookRuntimeStatus[]
  custom_hooks_count: number
}

export interface StarterPackSummary {
  id: string
  name: string
  stack_tag: string
  tagline: string
  description: string
  recommended: boolean
  auto_active: boolean
  matched_markers: string[]
  skill_slugs: string[]
  workflow_slugs: string[]
  already_installed: boolean
}

export interface StarterPackRecommendationReport {
  workspace_dir: string
  detected_stacks: string[]
  packs: StarterPackSummary[]
}

export type KnowledgeNodeDomain =
  | 'skill'
  | 'memory'
  | 'concept'
  | 'brain'
  | 'wiki'
  | 'workflow'
  | 'research'
  | 'knowledge'
  | 'resource'
  | 'session'
  | 'host'
  | 'code_subsystem'

export type GraphEdgeConfidence = 'extracted' | 'inferred' | 'ambiguous'

export interface KnowledgeGraphNode {
  id: string
  label: string
  domain: KnowledgeNodeDomain
  subtype: string
  shape: string
  summary_l0: string
  why_exists?: string | null
  parent_id?: string | null
  community_id: number
  degree: number
  in_degree: number
  out_degree: number
  centrality: number
  utility_score: number
  is_god_node: boolean
  is_orphan: boolean
  tags: string[]
  updated_at?: string | null
}

export interface KnowledgeGraphEdge {
  id: string
  from: string
  to: string
  kind: string
  confidence: GraphEdgeConfidence
  weight: number
  reason: string
  is_surprising: boolean
  persisted: boolean
}

export interface KnowledgeGraphCommunity {
  id: number
  label: string
  node_count: number
  internal_edges: number
  cohesion: number
  dominant_domain: string
  top_nodes: string[]
}

export interface KnowledgeGraphSurprisingBridge {
  from: string
  to: string
  from_label: string
  to_label: string
  from_domain: string
  to_domain: string
  from_community: number
  to_community: number
  kind: string
  confidence: GraphEdgeConfidence
  reason: string
  score: number
}

export interface KnowledgeGraphDomainCount {
  id: KnowledgeNodeDomain
  label: string
  shape: string
  count: number
}

export interface KnowledgeGraphSnapshot {
  generated_at: string
  node_count: number
  edge_count: number
  community_count: number
  orphan_count: number
  extracted_edges: number
  inferred_edges: number
  ambiguous_edges: number
  domains: KnowledgeGraphDomainCount[]
  nodes: KnowledgeGraphNode[]
  edges: KnowledgeGraphEdge[]
  communities: KnowledgeGraphCommunity[]
  god_nodes: string[]
  surprising_bridges: KnowledgeGraphSurprisingBridge[]
}

export interface KnowledgeGraphPathResult {
  from: string
  to: string
  found: boolean
  hops: number
  node_ids: string[]
  edges: KnowledgeGraphEdge[]
}

export interface PersonaGreetingSnapshot {
  agent_name: string
  persona_tagline?: string | null
  user_name?: string | null
  recent_project?: string | null
  recent_session_title?: string | null
  suggested_title: string
  suggested_subtitle: string
  mode: string
  subtitle_variant: string
  custom_title?: string | null
  custom_subtitle?: string | null
  allow_agent: boolean
}

export interface ToolLatticeHealthItem {
  tool_name: string
  alpha: number
  beta: number
  posterior_mean: number
  ranking_multiplier: number
  consecutive_failures: number
  total_calls: number
  circuit_open: boolean
}

export interface ToolLatticeReadCacheStats {
  hits: number
  misses: number
  hit_rate: number
  stale_epoch_drops: number
  external_drift_drops: number
  aba_aborted_stores: number
  invalidations: number
}

export interface ToolLatticeCatalogSummary {
  total_tools: number
  eager_tools: number
  deferred_tools: number
  mcp_tools: number
  open_circuits: number
  quarantined_mcp_pins: number
}

export interface ToolLatticeJargonItem {
  stem: string
  tool_name: string
  pos: number
  neg: number
  precision: number
}

export interface ToolLatticeTransitionItem {
  from_tool: string
  to_tool: string
  count: number
}

export interface McpToolPinRecord {
  server_name: string
  tool_name: string
  schema_sha256: string
  first_seen_at: string
  last_seen_at: string
  quarantined: boolean
  quarantine_reason?: string | null
}

export interface ToolLatticeReport {
  catalog: ToolLatticeCatalogSummary
  read_cache: ToolLatticeReadCacheStats
  health: ToolLatticeHealthItem[]
  jargon_aliases: ToolLatticeJargonItem[]
  transitions: ToolLatticeTransitionItem[]
  mcp_pins: McpToolPinRecord[]
}

export type ActiveView =
  | 'chat'
  | 'telemetry'
  | 'graph'
  | 'gateways'
  | 'memory'
  | 'automation'
  | 'appearance'
  | 'setup'
