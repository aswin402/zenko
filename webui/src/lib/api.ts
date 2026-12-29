import type { ComponentSlots, UiCustomization } from './types'
import {
  hydrateSavedCustomFonts,
  resolveMonoFontStack,
  resolveUiFontStack,
} from './fonts'
import { syncComponentChromeStyleTag } from './chrome'
import { SIGNATURE_COMPONENT_CHROME } from './signature-chrome'
import {
  ZENKO_DEFAULT_ACCENT_HEX,
  buildThemedKitsuneFaviconSvg,
} from './zenko-logo-data'
import { applyAppZoom, clampAppZoom, clampChatZoom } from './desktop'

export const DEFAULT_COMPONENT_SLOTS: ComponentSlots = {
  composer: {
    shell_variant: 'beui_pro_input',
    shell_border_style: 'inherit',
    shell_bg_style: 'inherit',
    shell_radius_style: 'inherit',
    model_picker_style: 'drilldown',
    model_trigger_chrome: 'bordered_filled',
    model_trigger_display: 'full',
    permission_trigger_display: 'full',
    zmode_trigger_display: 'full',
    model_picker_show_provider: false,
    model_picker_show_icon: true,
    model_picker_effort_display: 'hidden',
    send_button_shape: 'rounded_square',
    send_button_icon: 'arrow_up',
    context_meter: 'kokonut_meter',
    context_meter_chrome: 'minimal_bare',
    action_pills: 'solid_chip',
    border_animation: 'accent_orbit',
    animation_trigger: 'while_working',
    beam_color_variant: 'colorful',
    beam_strength: 0.7,
    show_attach: true,
    show_policy: true,
    show_streaming_toggle: true,
    show_thinking_control: true,
    thinking_selector_style: 'transitions_magnetic_slider',
    connectors_strip_style: 'uistacks_strip',
    show_chat_mode_toggle: true,
    chat_mode_toggle_style: 'uistacks_toggle',
    show_concise_toggle: true,
    concise_button_style: 'minimal_ghost',
    concise_button_shape: 'square',
    concise_button_chrome: 'border_only',
    concise_button_accent: '',
  },
  left_menubar: {
    frame_style: 'motion_brew_nav',
    sidebar_border_style: 'inherit',
    sidebar_bg_style: 'inherit',
    collapsed_rail_style: 'floating_pill',
    new_session_style: 'solid_primary',
    session_item_style: 'minimal_text',
    show_telemetry_badge: true,
    show_search: true,
    show_projects: true,
    show_chat_timestamps: false,
    show_profile_menu: false,
    profile_menu_style: 'motion_brew_profile',
  },
  right_menubar: {
    dock_style: 'glass_pill',
    dock_border_style: 'inherit',
    dock_bg_style: 'inherit',
    active_indicator: 'side_bar',
    show_mode_toggle: true,
    show_search_button: true,
    show_streaming_toggle: false,
    show_zmode_control: false,
    show_policy_control: false,
  },
  preview_sidebar: {
    shell_style: 'attached_split',
    tab_style: 'pill_tabs',
    width_preset: 'balanced',
    animation_style: 'smooth_glide',
    page_badge_style: 'floating_pill',
    auto_hide_dock: true,
    show_open_new_tab_button: true,
    show_website_preview_trigger: true,
    open_local_links_in_sidebar: true,
  },
  desktop_titlebar: {
    layout_mode: 'pinned',
    style: 'minimal',
    controls_style: 'minimal_icons',
    controls_side: 'right',
    height_px: 34,
    show_brand: true,
    show_logo: true,
    show_title: true,
    show_active_context: true,
    show_zoom_controls: true,
    zoom_style: 'bordered_pill',
    window_border_style: 'transparent',
    show_in_browser: false,
  },
  chat_page: {
    chat_style_preset: 'split_workbench',
    agent_flow_pillar: 'parallel_cards',
    background: 'clean',
    content_width: 'narrow',
    welcome_layout: 'top_hero',
    welcome_starter_style: 'hairline_cards',
    welcome_show_glow: true,
    chat_header_style: 'hidden',
    chat_header_border: 'hairline',
    chat_header_bg: 'transparent',
    mode_indicator_style: 'top_hairline',
    mode_float_menu_style: 'drawer_plan_bar',
    mode_float_menu_position: 'top_center',
    turn_spacing: 'balanced',
    prose_density: 'comfortable',
    show_user_label: true,
    assistant_surface_border: 'none',
    assistant_surface_bg: 'transparent',
    assistant_surface_radius: 'inherit',
    user_bubble: 'easeui_bubble',
    user_bubble_border: 'inherit',
    user_bubble_bg: 'surface',
    model_badge_style: 'minimal_text',
    thinking_style: 'collapsible_steps',
    tool_card_style: 'aui_tool_call_icon',
    show_avatars: true,
    agent_avatar_frame: 'bare',
    agent_avatar_color: '',
    user_avatar: 'hidden',
    user_avatar_frame: 'bare',
    user_avatar_color: '',
    scroller_style: 'chatcn_scroll',
    streaming_style: 'aui_streaming_text',
    emphasis_style: 'accent',
    heading_style: 'accent_underline',
    message_actions_style: 'beui_inline',
    approval_style: 'drawer_hold_confirm',
    activity_style: 'aui_tool_call_icon',
    loading_style: 'beui_loader',
    diff_style: 'chatcn_diff',
    shell_style: 'aui_terminal_block',
    code_block_style: 'chatcn_code_block',
    error_state_style: 'aui_error_card',
    stopped_run_style: 'aui_stopped_run',
    file_tree_style: 'minimal_flat',
    web_search_style: 'minimal_links',
    show_day_separators: true,
    loader_variant: 'dot-matrix',
    show_citations: true,
    citations_style: 'uistacks_citation',
    token_format: 'compact_decimal',
    skill_badge_style: 'segmented_tag',
    skill_badge_placement: 'header_inline',
    memory_badge_style: 'inherit',
    memory_badge_placement: 'inherit',
    timestamp_format: 'time_12h',
    task_list_style: 'minimal_rings',
    question_style: 'aui_question_flow',
    restore_points_style: 'uistacks_restore_points',
    execution_flow_mode: 'split_two_cards',
    chain_card_style: 'glass_surface',
    chain_border_style: 'hairline',
    chain_bg_fill: 'card_solid',
    chain_connector_style: 'step_nodes',
    chain_radius_style: 'inherit',
    chain_padding_style: 'balanced',
    show_intermediate_notes: true,
    chain_auto_expand_live: true,
    chain_collapse_on_complete: true,
    chain_default_open: true,
    split_cards_layout: 'stacked',
    element_border_style: 'inherit',
    element_bg_style: 'inherit',
    code_wrap_lines: false,
    divider_style: 'classic_line',
    markdown_style: 'editorial_warm',
    notice_banner_style: 'chatcn_banners',
    selection_toolbar_style: 'chatcn_floating',
    rich_blocks_style: 'compact_cards',
    artifact_styles: {},
    component_chrome: { ...SIGNATURE_COMPONENT_CHROME },
    chatcn_mode: 'interleaved',
    chatcn_message_layout: 'auto',
    agent_message_layout: 'flat',
    context_meter_menu_style: 'kokonut_dithered',
    composer_loader_style: 'libraries_border_beam',
    thinking_orb_state: 'working',
    send_button_effect: 'default',
    inline_chip_style: 'chatcn',
    agent_tree_rail_color_tone: 'custom',
    chatcn_tool_bash_variant: 'chatcn',
    chatcn_tool_web_search_variant: 'chatcn',
    chatcn_reasoning_variant: 'inline',
    chatcn_reasoning_live_visibility: 'auto_collapse',
    chatcn_tool_variant: 'inline_aui_merged',
    chatcn_tool_status_style: 'duration_check',
    chatcn_tool_status_show_duration: true,
    chatcn_thinking_variant: 'label',
    chatcn_run_status_variant: 'beui_reasoning_cascade',
    chatcn_markdown_density: 'default',
    chatcn_streaming_cadence: true,
    chatcn_streaming_caret: true,
    chatcn_composer_variant: 'fabrickit_textarea',
    chatcn_composer_width: 'compact',
    chatcn_send_button_shape: 'round',
    chatcn_context_meter_variant: 'beui_meter',
    chatcn_empty_state_align: 'center',
    chatcn_suggestions_variant: 'chips',
    chatcn_show_avatars: true,
    chatcn_show_meta: true,
    chatcn_code_line_numbers: true,
    chatcn_code_wrap: false,
    chatcn_show_permission_mode: true,
    chatcn_show_zmode: true,
    chatcn_show_context_meter: true,
    chatcn_border_style: 'none',
    chatcn_corner_style: 'inherit',
    chatcn_surface_bg: 'default',
    chatcn_composer_border: 'inherit',
    chatcn_composer_corners: 'inherit',
    chatcn_composer_bg: 'transparent',
    chatcn_specialized_tools: true,
    chatcn_trace_grouping: false,
    chatcn_trace_density: 'default',
    chatcn_show_read_aloud: true,
    chatcn_show_cost_display: false,
    chatcn_cost_variant: 'message',
    chatcn_show_sources: true,
    chatcn_show_memory_chips: true,
    chatcn_show_inline_chips: true,
    chatcn_show_message_actions: true,
    chatcn_show_scroll_to_bottom: true,
    chatcn_show_dividers: true,
    chatcn_show_checkpoints: true,
    chatcn_show_system_notices: true,
    chatcn_show_safety_notices: true,
    chatcn_show_agent_notifications: true,
    chatcn_show_plan: true,
    chatcn_plan_placement: 'agent_activity',
    chatcn_brainstorm_placement: 'agent_activity',
    chatcn_changed_files_placement: 'agent_activity',
    chatcn_clarification_trace_style: 'qa_compact',
    chatcn_enable_prompt_cards: true,
    chatcn_prompt_card_variant: 'chatgpt_canvas',
    chatcn_zcraft_card_variant: 'soft_pill',
    chatcn_zcraft_icon_style: 'monochrome',
    chatcn_media_gen_enabled: true,
    chatcn_image_gen_enabled: true,
    chatcn_image_gen_variant: 'beui_dither',
    chatcn_image_gen_size: 'balanced',
    chatcn_image_gen_badge_visibility: 'hover_only',
    chatcn_image_gen_interactive: true,
    chatcn_image_gen_show_prompt: true,
    chatcn_video_gen_enabled: true,
    chatcn_video_gen_variant: 'beui_cinema_dither',
    chatcn_video_player_style: 'minimal_bar',
    chatcn_video_gen_size: 'balanced',
    chatcn_video_gen_badge_visibility: 'hover_only',
    chatcn_video_gen_interactive: true,
    chatcn_video_gen_show_prompt: true,
    chatcn_media_gen_size: 'balanced',
    chatcn_media_gen_interactive: true,
    chatcn_media_gen_show_prompt: true,
    chatcn_show_todo_list: true,
    todo_drawer_max_rows: 4,
    todo_drawer_auto_hide_done: true,
    composer_queue_style: 'drawer_mono_stack',
    composer_drawer_auto_expand_blocking: true,
    composer_drawer_show_switcher: true,
    composer_drawer_switcher_style: 'minimal_text',
    composer_drawer_header_divider: false,
    composer_drawer_animation: 'inherit',
    composer_drawer_button_shape: 'pill',
    composer_drawer_button_style: 'ghost',
    composer_drawer_button_size: 'balanced',
    chatcn_show_subagents: true,
    chatcn_show_commit_cards: true,
    chatcn_enable_math: true,
    chatcn_enable_mermaid: true,
    chatcn_enable_json_viewer: true,
    chatcn_enable_ansi: true,
    chatcn_file_card_variant: 'default',
    chatcn_agent_card_variant: 'card',
    chatcn_rate_limit_variant: 'beui_alert',
    agent_tree_rail_style: 'curved',
    agent_tree_show_icons: true,
    agent_tree_show_durations: true,
    agent_tree_density: 'balanced',
    worked_for_style: 'minimal',
    worked_for_thoughts_style: 'minimal',
    worked_for_activity_style: 'card',
    worked_for_show_duration: true,
    worked_for_show_summary: false,
    worked_for_default_open: false,
    chatcn_show_attach_button: true,
    chatcn_show_model_picker: true,
    chatcn_thinking_show_loader: true,
    chatcn_thinking_loader_style: 'rareui_animated_icon',
    chatcn_matrix_rounded: true,
    chatcn_thinking_loader_speed: 'normal',
    chatcn_thinking_loader_dot_tone: 'theme_accent',
    chatcn_run_status_show_icon: true,
    chatcn_run_status_show_timer: true,
    chatcn_run_status_show_loader: true,
    composer_menu_animation: 'blur_rise',
    composer_menu_density: 'compact',
    chatcn_mode_switcher_variant: 'menu_chips',
    chatcn_inline_code_variant: 'accent_solid',
    chatcn_table_variant: 'aui_data_table',
    chatcn_snippet_variant: 'aimran_copy_command',
    chatcn_changed_files_variant: 'aui_file_tree',
    chatcn_test_results_variant: 'chatcn',
    chatcn_stack_trace_variant: 'card',
    chatcn_plan_variant: 'ai_elements_plan',
    chatcn_task_variant: 'ai_elements_task',
    chatcn_checkpoint_variant: 'ai_elements_checkpoint',
    chatcn_commit_variant: 'chatcn',
    chatcn_questionnaire_variant: 'drawer_option_list',
    chatcn_research_variant: 'ai_elements_cot',
    chatcn_retrieved_chunks_variant: 'score',
    chatcn_follow_ups_variant: 'list',
    chatcn_confirmation_variant: 'ai_elements_confirmation',
    chatcn_background_run_variant: 'card',
    chatcn_generation_stats_variant: 'panel',
    ai_elements_artifact_variant: 'card',
    ai_elements_file_tree_variant: 'beui_file_tree',
    ai_elements_inspector_variant: 'schema',
    show_assistant_header: true,
    show_header_timestamp: false,
    turn_meta_model_position: 'top',
    turn_meta_show_tokens: true,
    turn_meta_show_cached: false,
    turn_meta_show_cost: false,
    turn_meta_show_duration: false,
    turn_meta_show_timestamp: true,
    show_agent_avatar: true,
    show_user_avatar: true,
    chatcn_trace_variant: 'chatcn',
    uistacks_connectors_variant: 'uistacks_strip',
    chatcn_show_connectors_strip: false,
    uistacks_review_stack_variant: 'stacked',
    uistacks_redacted_mode: 'pill',
    uistacks_chat_search_variant: 'floating',
    chatcn_show_chat_search: false,
    uistacks_prompt_attachments_style: 'strip',
    uistacks_mention_prompt_style: 'pills',
    chatcn_memory_chip_variant: 'minimal_outline',
    chatcn_error_state_variant: 'drawer_minimal_strip',
    composer_loader_color_tone: 'iridescent',
    composer_loader_speed: 'normal',
    composer_loader_strength: 0.75,
    show_skill_badges: true,
    show_graph_badges: true,
    show_vault_badges: true,
    chatcn_show_changed_files: true,
    chatcn_show_brainstorm_cards: true,
    chatcn_show_orchestrator_strip: false,
    link_hover_style: 'slide',
    chat_checkbox_style: 'beui_checkbox',
    chat_scrollbar_style: 'accent_thin',
    chat_scrollbar_side: 'right',
    chat_scrollbar_width_px: 3,
    chat_scroll_indicator: 'heroui_scroll_shadow',
    chat_tooltip_style: 'accent_edge',
    chat_tooltip_shape: 'pill',
    chat_tooltip_motion: 'spring',
    chat_show_hover_hints: true,
    chat_popover_style: 'gooey',
    vertical_stream_style: 'transitions_reasoning',
    chatcn_reasoning_stream_style: 'beui_agent_activity',
    chatcn_tool_code_exec_variant: 'chatcn',
    chatcn_tool_file_read_variant: 'code_gutter',
    chatcn_tool_search_code_variant: 'grouped_matches',
    chatcn_tool_browser_variant: 'timeline_viewport',
    chatcn_tool_fallback_variant: 'structured_fields',
    activity_badges_position: 'under_header',
    show_workflow_badges: true,
    chatcn_trace_group_variant: 'chatcn',
    chatcn_system_notice_variant: 'chatcn',
    chatcn_safety_notice_variant: 'beui_alert',
    chatcn_agent_notification_variant: 'beui_animated_toast_stack',
    composer_cursor_style: 'skiper106_smooth',
    composer_cursor_speed: 'smooth',
    composer_input_animation: 'skiper106_focus',
    composer_focus_style: 'libraries_border_beam',
    composer_focus_color: 'custom',
    composer_focus_custom_color: '#ea5829',
    composer_focus_speed: 'normal',
    composer_focus_gradient: true,
    composer_focus_glow: true,
    composer_focus_width_px: 1.0,
    composer_focus_intensity: 'balanced',
    composer_loader_gradient: true,
    composer_loader_glow: true,
    chatcn_sources_variant: 'chatcn_source_document',
    composer_backdrop_style: 'soft_blur_shadow',
    composer_backdrop_blur_px: 6,
    composer_backdrop_shadow: true,
    composer_backdrop_shadow_density: 100,
    composer_backdrop_top_height_px: 22,
    chat_page_max_width_px: 960,
    chatcn_streaming_caret_style: 'vertical_beam',
    chatcn_read_aloud_variant: 'icon_button',
    prompt_attach_variant: 'ghost_icon',
    prompt_permission_variant: 'chatcn_dropdown',
    chatcn_math_variant: 'clean_block',
    chatcn_mermaid_variant: 'card_toolbar',
    chatcn_json_viewer_variant: 'borderless_tree',
    chatcn_ansi_output_variant: 'terminal_card',
    chatcn_subagent_variant: 'drawer_worker_rows',
    chatcn_handoff_variant: 'card_banner',
    composer_attachments_variant: 'aui_composer_attachments',
    composer_attachments_show_size: true,
    composer_autocomplete_enabled: true,
    composer_autocomplete_style: 'muted_ghost',
    composer_autocomplete_opacity: 48,
    composer_autocomplete_hint: 'tab_pill',
    chatcn_show_voice_mic: true,
    prompt_voice_mic_variant: 'morph_voice_pill',
    prompt_voice_mic_animation: 'eq_bars',
    prompt_voice_mic_idle_icon: 'mic',
    prompt_voice_mic_active_icon: 'rotating_square',
    prompt_voice_flow_style: 'minimal_strip',
    agent_phase_vocabulary: 'zenko_default',
    agent_phase_custom_words: {},
    worked_for_label_preset: 'worked_for',
    worked_for_custom_label: '',
    agent_activity_label_preset: 'agent_activity',
    agent_activity_custom_label: '',
    scroll_to_bottom_style: 'floating_circle',
    scroll_to_bottom_icon: 'chevron_down',
    scroll_to_bottom_position: 'center',
    empty_greeting_mode: 'time_of_day',
    empty_subtitle_variant: 'classic',
    empty_greeting_animation: 'none',
    empty_greeting_allow_agent: true,
    fabrickit_more_trigger_style: 'corner_dots',
    fabrickit_more_menu_style: 'clean_stack',
    prompt_attach_menu_style: 'minimal_icons',
    prompt_attach_menu_show_uploads: true,
    prompt_attach_menu_show_workspace: true,
    prompt_attach_menu_show_context: true,
    empty_greeting_show_name: false,
    empty_greeting_name: '',
    empty_greeting_title: '',
    empty_greeting_subtitle: '',
    background_skin: 'none',
    background_image_url: '',
    background_opacity: 55,
    background_blur_px: 0,
    background_scrim: 45,
    background_motion_speed: 'slow',
    starter_suggestions_mode: 'smart_resume',
    prompt_attach_icon: 'paperclip',
    chatcn_send_button_icon: 'arrow_up',
    agent_tree_rail_animation: 'none',
  },
  dashboard: {
    layout: 'bento_grid',
    widget_kit: 'echarts',
    recap_style: 'motion_brew_recap',
    chart_theme: 'monochrome_accent',
    heatmap_shape: 'square',
    heatmap_range: 'year',
    show_recap_card: true,
    show_quota_gauges: true,
    show_heatmap: true,
    show_storage_vault: true,
    show_api_keys: true,
    show_usage_meter: true,
    show_token_trends: true,
    show_tools_table: true,
    show_subagents_jobs: true,
    show_logs: true,
    show_faq: false,
  },
  browser: {
    chrome_style: 'minimal',
    window_controls: 'minimal_glyphs',
    beam_enabled: true,
    beam_style: 'md',
    beam_color_variant: 'theme_accent',
    beam_strength: 0.75,
    cursor_enabled: true,
    cursor_style: 'bibata_modern_ice',
    cursor_size_px: 24,
    floating_menu_enabled: true,
    floating_menu_position: 'bottom-center',
    page_agent_hud: true,
  },
  workspace_views: {
    cron_card_style: 'uistacks_scheduled_task',
    agent_roster_style: 'uistacks_agent_roster',
    model_fallback_style: 'uistacks_model_fallback',
    mcp_servers_style: 'uistacks_mcp_servers',
    agent_builder_style: 'uistacks_agent_builder',
  },
  knowledge_graph: {
    graph_style: 'universe',
    label_mode: 'hover_connected',
    default_layout: 'clusters',
    size_metric: 'uniform',
    hud_style: 'minimal_strip',
    show_community_hulls: true,
    show_arrows: true,
    show_labels: true,
    show_glow: true,
    show_particles: true,
    curved_links: false,
    show_space_field: true,
  },
}

const ACTIVE_REASONING_VARIANTS = new Set([
  'minimal',
  'inline',
  'card',
  'kokonut_reasoning',
  'terminal_monologue',
] as const)

const ACTIVE_REASONING_STREAM_STYLES = new Set([
  'transitions_reasoning',
  'beui_agent_activity',
  'aicss_thinking_reasoning',
  'accent_rail_scroll',
  'terminal_monologue',
] as const)

const REMOVED_USER_BUBBLES = new Set(['kryptonite_bubble', 'accent_tint', 'solid_accent'])
const REMOVED_ORB_STYLES = new Set([
  'fox_origami',
  'fox_cyber',
  'halaska_orb',
  'libraries_thinking_orb',
  'aicss_orb',
  'chatcn_motif',
])
const REMOVED_WORKED_FOR_STYLES = new Set(['pill', 'bar', 'card'])
const REMOVED_ATTACH_VARIANTS = new Set(['labeled_pill', 'dashed_chip'])
const LEGACY_MATRIX_LOADERS = new Set(['matrix_scan', 'matrix_twinkle', 'matrix_orbit', 'matrix_pulse'])

export type ActiveReasoningVariant =
  | 'minimal'
  | 'inline'
  | 'card'
  | 'kokonut_reasoning'
  | 'terminal_monologue'

export type ActiveReasoningStreamStyle =
  | 'transitions_reasoning'
  | 'beui_agent_activity'
  | 'aicss_thinking_reasoning'
  | 'accent_rail_scroll'
  | 'terminal_monologue'

export function normalizeReasoningVariant(raw?: string | null): ActiveReasoningVariant {
  if (raw && ACTIVE_REASONING_VARIANTS.has(raw as ActiveReasoningVariant)) {
    return raw as ActiveReasoningVariant
  }
  return 'minimal'
}

export function normalizeReasoningStreamStyle(raw?: string | null): ActiveReasoningStreamStyle {
  if (raw && ACTIVE_REASONING_STREAM_STYLES.has(raw as ActiveReasoningStreamStyle)) {
    return raw as ActiveReasoningStreamStyle
  }
  return 'transitions_reasoning'
}

export function normalizeUiCustomization(cfg: UiCustomization): UiCustomization {
  const c = cfg.components
  const rawChat = c?.chat_page
  const rawReasoningVar =
    rawChat?.chatcn_reasoning_variant ?? DEFAULT_COMPONENT_SLOTS.chat_page.chatcn_reasoning_variant
  const normalizedReasoningVar = normalizeReasoningVariant(rawReasoningVar)
  const promotedStream =
    !rawChat?.chatcn_reasoning_stream_style &&
    rawChat?.chatcn_reasoning_variant &&
    ACTIVE_REASONING_STREAM_STYLES.has(rawChat.chatcn_reasoning_variant as ActiveReasoningStreamStyle)
      ? rawChat.chatcn_reasoning_variant
      : (rawChat?.chatcn_reasoning_stream_style ??
          DEFAULT_COMPONENT_SLOTS.chat_page.chatcn_reasoning_stream_style)
  const normalizedStreamStyle = normalizeReasoningStreamStyle(promotedStream)

  const unifiedAccent = cfg.colors?.accent?.trim() || cfg.colors?.primary?.trim() || ''

  return {
    ...cfg,
    preset_id: cfg.preset_id || 'warm_terracotta',
    zenko_style_preset: cfg.zenko_style_preset || 'zenko_signature',
    colors: unifiedAccent
      ? { ...cfg.colors, primary: unifiedAccent, accent: unifiedAccent }
      : cfg.colors,
    surface: {
      card_border_style: 'inherit',
      card_bg_style: 'inherit',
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
      menu_open_animation:
        (cfg.surface?.menu_open_animation as any) ||
        (c?.chat_page?.composer_menu_animation as any) ||
        'blur_rise',
      element_chrome: 'borderless',
      table_style: 'striped',
      tooltip_style: 'minimal_glass',
      tooltip_shape: 'pill',
      tooltip_motion: 'spring',
      show_hover_hints: true,
      ...(cfg.surface || {}),
    },
    motion: {
      theme_transition: 'circle-blur',
      theme_toggle_icon: 'default',
      smooth_scroll: true,
      ...(cfg.motion || {}),
      orb_style:
        cfg.motion?.orb_style && REMOVED_ORB_STYLES.has(cfg.motion.orb_style)
          ? 'hidden'
          : (cfg.motion?.orb_style ?? 'hidden'),
    },
    layout: {
      ...(cfg.layout || {}),
      app_zoom_percent: clampAppZoom(cfg.layout?.app_zoom_percent),
      chat_zoom_percent: clampChatZoom(cfg.layout?.chat_zoom_percent),
    },
    components: {
      composer: { ...DEFAULT_COMPONENT_SLOTS.composer, ...(c?.composer || {}) },
      left_menubar: { ...DEFAULT_COMPONENT_SLOTS.left_menubar, ...(c?.left_menubar || {}) },
      right_menubar: { ...DEFAULT_COMPONENT_SLOTS.right_menubar, ...(c?.right_menubar || {}) },
      preview_sidebar: {
        ...DEFAULT_COMPONENT_SLOTS.preview_sidebar,
        ...(c?.preview_sidebar || {}),
      },
      desktop_titlebar: {
        ...DEFAULT_COMPONENT_SLOTS.desktop_titlebar,
        ...(c?.desktop_titlebar || {}),
      },
      chat_page: {
        ...DEFAULT_COMPONENT_SLOTS.chat_page,
        ...(rawChat || {}),
        chatcn_reasoning_variant: normalizedReasoningVar,
        chatcn_reasoning_stream_style: normalizedStreamStyle,
        chatcn_thinking_loader_style:
          rawChat?.chatcn_thinking_loader_style && LEGACY_MATRIX_LOADERS.has(rawChat.chatcn_thinking_loader_style)
            ? 'matrix_adaptive'
            : (rawChat?.chatcn_thinking_loader_style ?? DEFAULT_COMPONENT_SLOTS.chat_page.chatcn_thinking_loader_style),
        agent_tree_rail_animation: rawChat?.agent_tree_rail_animation ?? 'none',
        chat_scrollbar_side: rawChat?.chat_scrollbar_side === 'left' ? 'left' : 'right',
        user_bubble:
          rawChat?.user_bubble && REMOVED_USER_BUBBLES.has(rawChat.user_bubble)
            ? 'soft_card'
            : (rawChat?.user_bubble ?? DEFAULT_COMPONENT_SLOTS.chat_page.user_bubble),
        worked_for_style:
          rawChat?.worked_for_style && REMOVED_WORKED_FOR_STYLES.has(rawChat.worked_for_style)
            ? 'minimal'
            : (rawChat?.worked_for_style ?? DEFAULT_COMPONENT_SLOTS.chat_page.worked_for_style),
        context_meter_menu_style:
          rawChat?.context_meter_menu_style === 'uiarc_arc_panel'
            ? 'detailed_breakdown'
            : (rawChat?.context_meter_menu_style ?? DEFAULT_COMPONENT_SLOTS.chat_page.context_meter_menu_style),
        chatcn_checkpoint_variant:
          rawChat?.chatcn_checkpoint_variant === 'uistacks_restore_points'
            ? 'chatcn'
            : (rawChat?.chatcn_checkpoint_variant ?? DEFAULT_COMPONENT_SLOTS.chat_page.chatcn_checkpoint_variant),
        prompt_attach_variant:
          rawChat?.prompt_attach_variant && REMOVED_ATTACH_VARIANTS.has(rawChat.prompt_attach_variant)
            ? 'ghost_icon'
            : (rawChat?.prompt_attach_variant ?? DEFAULT_COMPONENT_SLOTS.chat_page.prompt_attach_variant),
        scroller_style:
          rawChat?.scroller_style === 'aui_conversation_map' || rawChat?.scroller_style === 'beui_scroller'
            ? 'chatcn_scroll'
            : (rawChat?.scroller_style ?? DEFAULT_COMPONENT_SLOTS.chat_page.scroller_style),
        artifact_styles: { ...(rawChat?.artifact_styles || {}) },
        component_chrome:
          rawChat?.component_chrome !== undefined
            ? { ...rawChat.component_chrome }
            : { ...(DEFAULT_COMPONENT_SLOTS.chat_page.component_chrome || {}) },
      },
      dashboard: { ...DEFAULT_COMPONENT_SLOTS.dashboard!, ...(c?.dashboard || {}) },
      browser: { ...DEFAULT_COMPONENT_SLOTS.browser!, ...(c?.browser || {}) },
      workspace_views: {
        ...DEFAULT_COMPONENT_SLOTS.workspace_views!,
        ...(c?.workspace_views || {}),
      },
      knowledge_graph: {
        ...DEFAULT_COMPONENT_SLOTS.knowledge_graph!,
        ...(c?.knowledge_graph || {}),
      },
    },
  }
}

export function getByPath(obj: any, path: string): any {
  return path.split('.').reduce((acc, key) => (acc == null ? undefined : acc[key]), obj)
}

const FORBIDDEN_PATH_KEYS = new Set(['__proto__', 'constructor', 'prototype'])

export function setByPath(obj: any, path: string, value: any): void {
  const parts = path.split('.')
  let cur = obj
  for (let i = 0; i < parts.length - 1; i += 1) {
    const key = parts[i]
    if (FORBIDDEN_PATH_KEYS.has(key)) return
    if (cur[key] == null || typeof cur[key] !== 'object') {
      cur[key] = {}
    }
    cur = cur[key]
  }
  const leaf = parts[parts.length - 1]
  if (FORBIDDEN_PATH_KEYS.has(leaf)) return
  cur[leaf] = value
}

export const DEFAULT_TOAST_NOTIFICATIONS: import('./types').ToastNotificationsConfig = {
  enabled: true,
  turn_completed: false,
  task_completed: true,
  clarifications: true,
  approvals: true,
  skills_workflows: true,
  memory_graph: true,
  research_vault: true,
  system_actions: true,
  errors: true,
}

export async function api<T = any>(url: string, opts: RequestInit = {}): Promise<T> {
  const { headers, ...rest } = opts
  const res = await fetch(url, {
    ...rest,
    headers: {
      'Content-Type': 'application/json',
      ...(headers || {}),
    },
  })
  const text = await res.text()
  let data: any = {}
  try {
    data = text ? JSON.parse(text) : {}
  } catch {
    data = { raw: text }
  }
  if (!res.ok) {
    if (res.status === 413) {
      throw new Error(
        data.error ||
          'Attachment payload exceeds the 32 MB request limit. Try smaller or fewer files.',
      )
    }
    throw new Error(data.error || `Request failed (${res.status})`)
  }
  return data as T
}

const SCROLLBAR_COLOR_BASE: Readonly<Record<string, string>> = {
  theme_accent: 'var(--accent)',
  muted_neutral: 'var(--muted)',
  foreground: 'var(--fg)',
  border_strong: 'var(--border-strong)',
}

const SCROLLBAR_STYLE_ALPHA: Readonly<Record<string, [number, number]>> = {
  accent_thin: [54, 88],
  muted_thin: [42, 74],
  minimal: [30, 76],
}

export function resolveGlobalScrollbarTokens(surface: UiCustomization['surface']) {
  const styleKey = surface.scrollbar_style || 'accent_thin'
  const colorKey = surface.scrollbar_color || 'theme_accent'
  const customHex = (surface.scrollbar_custom_color || '').trim()
  const isValidHex = /^#([0-9a-fA-F]{3}|[0-9a-fA-F]{6})$/.test(customHex)
  const baseColor =
    colorKey === 'custom' && isValidHex
      ? customHex
      : styleKey === 'muted_thin' && colorKey === 'theme_accent'
        ? 'var(--muted)'
        : SCROLLBAR_COLOR_BASE[colorKey] || 'var(--accent)'
  const [idlePct, hoverPct] = SCROLLBAR_STYLE_ALPHA[styleKey] || SCROLLBAR_STYLE_ALPHA.accent_thin
  const widthPx = Math.max(2, Math.min(12, Math.round(Number(surface.scrollbar_width_px ?? 4))))
  const thumbHeightPx = Math.max(
    10,
    Math.min(64, Math.round(Number(surface.scrollbar_thumb_height_px ?? 20))),
  )
  const horizontalThumbWidthPx = Math.max(
    16,
    Math.min(120, Math.round(Number(surface.scrollbar_horizontal_thumb_width_px ?? 36))),
  )
  return {
    styleKey,
    colorKey,
    widthPx,
    thumbHeightPx,
    horizontalThumbWidthPx,
    thumb: `color-mix(in srgb, ${baseColor} ${idlePct}%, transparent)`,
    thumbHover: `color-mix(in srgb, ${baseColor} ${hoverPct}%, transparent)`,
  }
}

export function resolveGlobalMenuOpenAnimation(
  surface?: UiCustomization['surface'],
  chatSlot?: UiCustomization['components']['chat_page'],
): NonNullable<UiCustomization['surface']['menu_open_animation']> {
  const globalAnim = surface?.menu_open_animation
  if (globalAnim) {
    return globalAnim as NonNullable<UiCustomization['surface']['menu_open_animation']>
  }
  const legacyComposerAnim = chatSlot?.composer_menu_animation
  if (legacyComposerAnim) {
    return legacyComposerAnim as NonNullable<UiCustomization['surface']['menu_open_animation']>
  }
  return 'transitions_dropdown'
}

export function applyUiCustomization(cfg: UiCustomization) {
  const root = document.documentElement
  const c = cfg.colors
  const set = (k: string, v: string) => root.style.setProperty(k, v)

  set('--bg', c.background)
  set('--surface', c.surface)
  set('--card', c.card)
  set('--border', c.border)
  set('--border-strong', `color-mix(in srgb, ${c.foreground} 18%, ${c.border})`)
  set('--fg', c.foreground)
  set('--muted', c.muted)
  const activeAccent = c.accent || c.primary
  set('--primary', activeAccent)
  set('--primary-fg', c.primary_foreground)
  set('--accent', activeAccent)
  set('--destructive', c.destructive)
  set('--success', c.success)
  set('--warning', c.warning)

  const radius = Math.min(24, Math.max(0, Number(cfg.surface.radius_px ?? 10)))
  set('--radius', `${radius}px`)
  set('--radius-sm', `${Math.max(2, radius - 4)}px`)
  set('--radius-lg', `${Math.min(28, radius + 6)}px`)

  const baseSize = Math.min(18, Math.max(12, Number(cfg.typography.base_size_px ?? 14)))
  set('--text-base', `${baseSize}px`)
  set('--icon-size', `${Math.min(24, Math.max(12, Number(cfg.icons.size_px ?? 16)))}px`)
  set('--icon-stroke', `${Math.min(2.5, Math.max(1.0, Number(cfg.icons.stroke_width ?? 1.75)))}`)

  hydrateSavedCustomFonts().catch(() => {})
  const uiFontStack = resolveUiFontStack(cfg.typography.ui_font, cfg.typography.custom_ui_font)
  const monoFontStack = resolveMonoFontStack(
    cfg.typography.mono_font,
    cfg.typography.custom_mono_font,
  )
  set('--font-sans', uiFontStack)
  set('--font-display', uiFontStack)
  set('--font-mono', monoFontStack)

  const motionMap: Record<string, [string, string]> = {
    snappy: ['150ms', 'cubic-bezier(0.16, 1, 0.3, 1)'],
    fluid_spring: ['260ms', 'cubic-bezier(0.34, 1.4, 0.64, 1)'],
    reduced: ['80ms', 'linear'],
    instant: ['0ms', 'linear'],
  }
  const [ms, ease] = motionMap[cfg.motion.preset] || motionMap.snappy
  set('--motion-ms', ms)
  set('--motion-ease', ease)

  const resolvedMode =
    cfg.mode === 'system'
      ? (typeof window !== 'undefined' && window.matchMedia?.('(prefers-color-scheme: light)').matches
          ? 'light'
          : 'dark')
      : cfg.mode
  root.dataset.mode = resolvedMode
  root.classList.toggle('dark', resolvedMode !== 'light')
  try {
    if (typeof window !== 'undefined') {
      window.localStorage.setItem(
        'zenko:boot:theme',
        JSON.stringify({ bg: c.background, fg: c.foreground, mode: resolvedMode }),
      )
    }
  } catch {
    /* ignore storage errors */
  }
  root.dataset.surface = cfg.surface.card_style
  root.dataset.cardBorder = cfg.surface.card_border_style || 'inherit'
  root.dataset.cardBg = cfg.surface.card_bg_style || 'inherit'
  root.dataset.borderContrast = cfg.surface.border_contrast || 'normal'
  root.dataset.bgPattern = cfg.surface.bg_pattern
  const sb = resolveGlobalScrollbarTokens(cfg.surface)
  const chatSbStyle = cfg.components?.chat_page?.chat_scrollbar_style || sb.styleKey
  const chatSbWidth = Math.max(
    2,
    Math.min(12, Math.round(Number(cfg.components?.chat_page?.chat_scrollbar_width_px ?? sb.widthPx))),
  )
  root.dataset.scrollbar = sb.styleKey
  root.dataset.chatScrollbar = chatSbStyle
  root.dataset.chatScrollbarSide = cfg.components?.chat_page?.chat_scrollbar_side === 'left' ? 'left' : 'right'
  set('--scrollbar-size', `${sb.widthPx}px`)
  set('--scrollbar-thumb-height', `${sb.thumbHeightPx}px`)
  set('--scrollbar-h-thumb-width', `${sb.horizontalThumbWidthPx}px`)
  set('--scrollbar-thumb', sb.thumb)
  set('--scrollbar-thumb-hover', sb.thumbHover)
  // Chat scrollbar tokens respect chat_page scrollbar width/style while sharing theme palette
  set('--chat-scrollbar-size', `${chatSbWidth}px`)
  set('--chat-scrollbar-thumb', sb.thumb)
  set('--chat-scrollbar-thumb-hover', sb.thumbHover)
  root.dataset.menuOpenAnim = resolveGlobalMenuOpenAnimation(cfg.surface, cfg.components?.chat_page)
  root.dataset.popoverStyle = cfg.surface.popover_style || 'gooey'
  if (typeof window !== 'undefined') {
    window.dispatchEvent(new Event('zenko-scrollbar-updated'))
  }
  root.dataset.chatLinkHover =
    cfg.components?.chat_page?.link_hover_style || cfg.surface.link_hover_style || 'zenko_underline'
  root.dataset.chatTooltipStyle = cfg.surface.tooltip_style || 'accent_edge'
  root.dataset.chatTooltipShape = cfg.surface.tooltip_shape || 'pill'
  root.dataset.chatTooltipMotion = cfg.surface.tooltip_motion || 'spring'
  root.dataset.scrollIndicator = cfg.surface.scroll_indicator || 'none'
  root.dataset.inputCaret = cfg.surface.input_caret_style || 'skiper106_smooth'
  root.dataset.tabsVariant = cfg.surface.tabs_variant || 'pill'
  root.dataset.elementChrome = cfg.surface.element_chrome || 'minimal'
  root.dataset.elementBorder = cfg.components?.chat_page?.element_border_style || 'inherit'
  root.dataset.elementBg = cfg.components?.chat_page?.element_bg_style || 'inherit'
  root.dataset.proseDensity = cfg.components?.chat_page?.prose_density || 'comfortable'
  root.dataset.codeWrap = cfg.components?.chat_page?.code_wrap_lines ? 'true' : 'false'
  root.dataset.emphasisStyle = cfg.components?.chat_page?.emphasis_style || 'accent'
  root.dataset.headingStyle = cfg.components?.chat_page?.heading_style || 'accent'
  root.dataset.markdownStyle = cfg.components?.chat_page?.markdown_style || 'default'
  root.dataset.tableStyle = cfg.surface.table_style || 'borderless'
  root.dataset.tooltipStyle = cfg.surface.tooltip_style || 'accent_edge'
  root.dataset.tooltipShape = cfg.surface.tooltip_shape || 'pill'
  root.dataset.tooltipMotion = cfg.surface.tooltip_motion || 'spring'
  root.dataset.btnStyle = cfg.buttons.style
  root.dataset.btnShape = cfg.buttons.shape
  root.dataset.btnSize = cfg.buttons.size
  root.dataset.btnMotion = cfg.buttons.motion
  root.dataset.iconStyle = cfg.icons.style
  root.dataset.iconPack = cfg.icons.pack
  root.dataset.density = cfg.layout.density
  root.dataset.sidebar = cfg.layout.sidebar_mode
  root.dataset.chatLayout = cfg.layout.chat_layout
  root.dataset.orbStyle = cfg.motion.orb_style
  root.dataset.themeTransition = cfg.motion.theme_transition || 'circle-blur'
  root.dataset.themeToggleIcon = cfg.motion.theme_toggle_icon || 'default'

  syncComponentChromeStyleTag(cfg.components?.chat_page?.component_chrome)
  updateDynamicFoxFavicon(c.accent)
  applyAppZoom(cfg.layout?.app_zoom_percent ?? 100)
}

function sanitizeSvgColor(raw: string): string {
  const trimmed = String(raw || '').trim()
  if (!trimmed || trimmed.length > 64) return ZENKO_DEFAULT_ACCENT_HEX
  for (let i = 0; i < trimmed.length; i += 1) {
    const ch = trimmed.charCodeAt(i)
    const ok =
      (ch >= 48 && ch <= 57) || // 0-9
      (ch >= 65 && ch <= 90) || // A-Z
      (ch >= 97 && ch <= 122) || // a-z
      ch === 35 || // #
      ch === 40 || // (
      ch === 41 || // )
      ch === 37 || // %
      ch === 44 || // ,
      ch === 46 || // .
      ch === 32 || // space
      ch === 45 || // -
      ch === 47 // /
    if (!ok) return ZENKO_DEFAULT_ACCENT_HEX
  }
  const lower = trimmed.toLowerCase()
  if (lower.includes('url(') || lower.includes('expression(') || lower.includes('//')) {
    return ZENKO_DEFAULT_ACCENT_HEX
  }
  return trimmed
}

let lastFaviconAccent = ''

function updateDynamicFoxFavicon(accent: string) {
  if (typeof document === 'undefined') return
  const safeAccent = sanitizeSvgColor(accent)
  if (safeAccent === lastFaviconAccent) return
  lastFaviconAccent = safeAccent
  const svg = buildThemedKitsuneFaviconSvg(safeAccent)
  let link = document.querySelector<HTMLLinkElement>('link[rel="icon"]')
  if (!link) {
    link = document.createElement('link')
    link.rel = 'icon'
    link.type = 'image/svg+xml'
    document.head.appendChild(link)
  }
  link.href = `data:image/svg+xml,${encodeURIComponent(svg)}`
}

export function formatTimeShort(iso?: string): string {
  if (!iso) return ''
  try {
    return new Date(iso).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' })
  } catch {
    return ''
  }
}

export type TokenDisplayFormat = 'compact_whole' | 'compact_decimal' | 'grouped' | 'raw'

const TOKEN_FORMATTERS: Record<TokenDisplayFormat, (n: number) => string> = {
  compact_whole: (n) => {
    const abs = Math.abs(n)
    if (abs >= 1_000_000) return `${(n / 1_000_000).toFixed(1)}M`
    if (abs >= 1_000) return `${Math.round(n / 1_000)}k`
    return String(Math.round(n))
  },
  compact_decimal: (n) => {
    const abs = Math.abs(n)
    if (abs >= 1_000_000) return `${(n / 1_000_000).toFixed(2)}M`
    if (abs >= 1_000) return `${(n / 1_000).toFixed(1)}k`
    return String(Math.round(n))
  },
  grouped: (n) => Math.round(n).toLocaleString('en-US'),
  raw: (n) => String(Math.round(n)),
}

export function formatTokenCount(
  n: number,
  format: TokenDisplayFormat = 'compact_whole',
): string {
  if (!Number.isFinite(n)) return '0'
  return (TOKEN_FORMATTERS[format] ?? TOKEN_FORMATTERS.compact_whole)(n)
}

export function formatCompactTokens(n: number): string {
  return formatTokenCount(n, 'compact_decimal')
}

const HTML_ESCAPE_MAP: Record<string, string> = {
  '&': '&amp;',
  '<': '&lt;',
  '>': '&gt;',
  '"': '&quot;',
  "'": '&#39;',
}

export function escapeHtml(raw: string): string {
  const s = String(raw)
  let out = ''
  for (let i = 0; i < s.length; i += 1) {
    const ch = s[i]
    out += HTML_ESCAPE_MAP[ch] ?? ch
  }
  return out
}

export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return '0 B'
  const units = ['B', 'KB', 'MB', 'GB', 'TB'] as const
  let v = bytes
  let idx = 0
  while (v >= 1024 && idx < units.length - 1) {
    v /= 1024
    idx += 1
  }
  return idx === 0 ? `${Math.round(v)} B` : `${v.toFixed(v >= 100 ? 0 : 1)} ${units[idx]}`
}
