#![allow(dead_code)]
//! Declarative Appearance & Component Studio schema served dynamically to the WebUI.
//! Every category, hierarchical sub-group, inside component page, and selectable option
//! lives here so the frontend renders the entire hierarchical Studio without hardcoding menus.

use serde::Serialize;

#[derive(Debug, Clone, Copy, Serialize)]
pub struct StudioOption {
    pub value: &'static str,
    pub label: &'static str,
    pub hint: &'static str,
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ControlKind {
    Cards,
    Toggle,
    Range,
    Text,
    IconOverrides,
    Color,
    SurfaceChrome,
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct StudioControl {
    /// Dot-separated path inside `UiCustomization` (e.g. `components.composer.shell_variant`).
    pub path: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    pub kind: ControlKind,
    pub options: &'static [StudioOption],
    pub min: Option<f32>,
    pub max: Option<f32>,
    pub step: Option<f32>,
    pub unit: &'static str,
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct StudioSubComponent {
    pub id: &'static str,
    /// Optional nested hierarchy group label inside the Left Menubar (empty = direct child).
    pub group: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    pub preview: &'static str,
    pub controls: &'static [StudioControl],
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct StudioCategory {
    pub id: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    pub preview: &'static str,
    pub sub_components: &'static [StudioSubComponent],
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct ChatUiPresetEntry {
    pub path: &'static str,
    pub value: &'static str,
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct ChatUiPresetToggle {
    pub path: &'static str,
    pub value: bool,
}

/// Declarative prebuilt Chat UI style archetype served via `/api/bootstrap`.
/// Applies a cohesive multi-component chat configuration (layout, execution chain mode,
/// welcome screen, header, bubbles, surfaces, composer) while strictly preserving the
/// user's active global theme colors and global fonts.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct ChatUiStylePreset {
    pub id: &'static str,
    pub label: &'static str,
    pub tagline: &'static str,
    pub description: &'static str,
    pub execution_flow_mode: &'static str,
    pub chat_layout: &'static str,
    pub entries: &'static [ChatUiPresetEntry],
    pub toggles: &'static [ChatUiPresetToggle],
}

pub const CHAT_UI_STYLE_PRESETS: &[ChatUiStylePreset] = &[
    ChatUiStylePreset {
        id: "interleaved",
        label: "Interleaved Trace",
        tagline: "Thought > + borderless tool rows + interim updates + Thinking shimmer",
        description: "Chronological ChatCN agent trace: quiet Thought disclosure, clean borderless tool rows with timings, inline interim updates, and live Thinking shimmer.",
        execution_flow_mode: "interleaved",
        chat_layout: "editorial",
        entries: &[
            ChatUiPresetEntry { path: "components.chat_page.chatcn_mode", value: "interleaved" },
            ChatUiPresetEntry { path: "components.chat_page.chatcn_reasoning_variant", value: "minimal" },
            ChatUiPresetEntry { path: "components.chat_page.chatcn_tool_variant", value: "inline" },
            ChatUiPresetEntry { path: "components.chat_page.chatcn_thinking_variant", value: "label" },
            ChatUiPresetEntry { path: "components.chat_page.chatcn_message_layout", value: "auto" },
        ],
        toggles: &[
            ChatUiPresetToggle { path: "components.chat_page.chatcn_streaming_cadence", value: true },
            ChatUiPresetToggle { path: "components.chat_page.chatcn_streaming_caret", value: true },
        ],
    },
    ChatUiStylePreset {
        id: "calm_status",
        label: "Calm Live Status",
        tagline: "Single animated Writing 3s / Thinking row + clean streaming output",
        description: "Distraction-free ChatCN mode: hides tool rows behind a single animated shimmer status line (`Writing 3s`, `Thinking`, `Searching`) directly above streaming prose.",
        execution_flow_mode: "calm_status",
        chat_layout: "editorial",
        entries: &[
            ChatUiPresetEntry { path: "components.chat_page.chatcn_mode", value: "calm_status" },
            ChatUiPresetEntry { path: "components.chat_page.chatcn_run_status_variant", value: "plain" },
            ChatUiPresetEntry { path: "components.chat_page.chatcn_message_layout", value: "auto" },
        ],
        toggles: &[
            ChatUiPresetToggle { path: "components.chat_page.chatcn_streaming_cadence", value: true },
            ChatUiPresetToggle { path: "components.chat_page.chatcn_streaming_caret", value: true },
        ],
    },
    ChatUiStylePreset {
        id: "vertical_stream",
        label: "Vertical Live Stream",
        tagline: "Thinking animation -> Live Thinking stream -> Tool Calls -> Output",
        description: "Structured vertical ChatCN progression: live Thinking animation on top, live expanded thinking stream underneath, stacked tool calls below, and agent output last.",
        execution_flow_mode: "vertical_stream",
        chat_layout: "editorial",
        entries: &[
            ChatUiPresetEntry { path: "components.chat_page.chatcn_mode", value: "vertical_stream" },
            ChatUiPresetEntry { path: "components.chat_page.chatcn_thinking_variant", value: "timer" },
            ChatUiPresetEntry { path: "components.chat_page.chatcn_reasoning_variant", value: "inline" },
            ChatUiPresetEntry { path: "components.chat_page.chatcn_tool_variant", value: "inline" },
            ChatUiPresetEntry { path: "components.chat_page.chatcn_message_layout", value: "auto" },
        ],
        toggles: &[
            ChatUiPresetToggle { path: "components.chat_page.chatcn_streaming_cadence", value: true },
            ChatUiPresetToggle { path: "components.chat_page.chatcn_streaming_caret", value: true },
        ],
    },
];

pub(crate) const OPT_CHATCN_MODE: &[StudioOption] = &[
    StudioOption { value: "interleaved", label: "Interleaved Trace", hint: "Single-turn curved tree-rail thoughts, unwrapped tools & context compaction; auto-folds prior phases and collapses into 'Worked for' once done" },
    StudioOption { value: "calm_status", label: "Calm Live Status", hint: "Single animated Writing / Searching / Working status while running; collapses full trace & compaction into 'Worked for' once done" },
    StudioOption { value: "vertical_stream", label: "Vertical Stream", hint: "Thinking animation -> scrollable BeUI Agent Activity stream -> tools & compaction -> output; collapses into 'Worked for' once complete" },
];

pub(crate) const OPT_VERTICAL_STREAM_STYLE: &[StudioOption] = &[
    StudioOption { value: "transitions_reasoning", label: "Transitions.dev Reasoning Stream (Default)", hint: "Masked 5-line auto-scrolling thinking stream + 5-latest-tools scrollable feed" },
    StudioOption { value: "beui_agent_activity", label: "BeUI Agent Activity Stream", hint: "@beui/agent-activity spring-gliding scrollable reasoning text & tool feed with soft top fade mask" },
    StudioOption { value: "aicss_scroll", label: "Scrollable Viewport", hint: "Bounded auto-scrolling 5-line thinking & 5-tool viewport with edge fade and tree-rail steps" },
];

pub(crate) const OPT_CHATCN_REASONING_STREAM_STYLE: &[StudioOption] = &[
    StudioOption { value: "transitions_reasoning", label: "Transitions.dev Reasoning Stream", hint: "Masked 5-line auto-scrolling reasoning viewport stepping live thoughts smoothly upward (Default)" },
    StudioOption { value: "beui_agent_activity", label: "BeUI Agent Activity Stream", hint: "@beui/agent-activity spring-gliding scrollable reasoning text stream with soft fade mask" },
    StudioOption { value: "aicss_thinking_reasoning", label: "AICSS Scrollable Reasoning", hint: "aicss.dev shimmering header & feathered scrollable reasoning trace" },
    StudioOption { value: "accent_rail_scroll", label: "Accent Rail Scroll", hint: "Crisp 2px global-accent left rail with smooth feathered 5-line scrollable thought trace" },
    StudioOption { value: "terminal_monologue", label: "Terminal Monologue Stream", hint: "Monospace `$ thought stream` 5-line scrollable developer trace container" },
];

pub(crate) const OPT_REASONING_LIVE_VISIBILITY: &[StudioOption] = &[
    StudioOption { value: "auto_collapse", label: "Show While Thinking → Auto-Hide", hint: "Opens live reasoning text while actively thinking, then automatically folds once thinking finishes (Default)" },
    StudioOption { value: "always_hide", label: "Always Hide (Collapsed)", hint: "Keeps Thought process collapsed even while thinking — click the row anytime to peek manually" },
    StudioOption { value: "always_show", label: "Always Show (Expanded)", hint: "Keeps Thought process expanded both while thinking and after completion unless manually folded" },
];

pub(crate) const OPT_AGENT_TREE_RAIL_STYLE: &[StudioOption] = &[
    StudioOption { value: "curved", label: "Curved Elbow", hint: "Smooth curved branch elbows connecting each thought, tool, and compaction step (Default)" },
    StudioOption { value: "hierarchy_line", label: "Hierarchy Line", hint: "Clean continuous vertical hierarchy guide matching the Studio left navigation rail" },
    StudioOption { value: "ai_elements_cot", label: "AI Elements Chain of Thought", hint: "shadcn/ui AI Elements vertical Chain of Thought spine with clean borderless step icons" },
    StudioOption { value: "dissolve_progress", label: "Dissolve Progress Steps", hint: "Dissolve-UI vertical progressive fill spine with luminous morphing step nodes" },
    StudioOption { value: "lp_check_timeline", label: "Check Timeline Spine", hint: "Vertical progressive check-timeline rail with spring-popping completion badges & active ring" },
    StudioOption { value: "lp_route_pulse", label: "Route Pulse Timeline", hint: "Vertical progressive gradient route spine with pulsing active beacon halo" },
    StudioOption { value: "straight", label: "Straight Rail", hint: "Clean crisp vertical guide line with perpendicular ticks" },
    StudioOption { value: "dotted", label: "Dotted Guide", hint: "Subtle dashed vertical guide rail along execution steps" },
    StudioOption { value: "step_nodes", label: "Step Nodes", hint: "Vertical rail anchored with compact icon markers per step" },
    StudioOption { value: "minimal", label: "Borderless Indent", hint: "Clean indented rows without connector lines" },
];

pub(crate) const OPT_AGENT_TREE_RAIL_ANIMATION: &[StudioOption] = &[
    StudioOption { value: "none", label: "Static Clean", hint: "Calm static tree rail connector with zero motion (Default)" },
    StudioOption { value: "dissolve_flow", label: "Dissolve Progress Flow", hint: "Vertical dissolve-ui progressive fill sweep flowing cleanly along Curved Elbow, Hierarchy Line & CoT rails" },
    StudioOption { value: "progressive_fill", label: "Check-Timeline Fill", hint: "Progressive top-to-bottom accent line fill & spring step settle across completed and active rows" },
    StudioOption { value: "pulse_travel", label: "Route Pulse Beacon", hint: "Traveling vertical pulse glow & halo breathing along the active rail segment" },
    StudioOption { value: "check_pop", label: "Kinetic Step Pop", hint: "Crisp spring-pop entrance on each step icon as thoughts and tools complete" },
];

pub(crate) const OPT_TREE_RAIL_COLOR_TONE: &[StudioOption] = &[
    StudioOption { value: "theme_border", label: "Theme Border", hint: "Subtle structural hairline matching your global theme border (Default)" },
    StudioOption { value: "theme_accent", label: "Theme Accent", hint: "Highlights the execution tree rail in your global theme accent" },
    StudioOption { value: "foreground", label: "Pure Ink", hint: "Crisp high-contrast monochrome connector line" },
    StudioOption { value: "muted", label: "Soft Muted", hint: "Quiet low-glare neutral connector rail" },
    StudioOption { value: "emerald", label: "Emerald", hint: "Calm emerald connector line" },
    StudioOption { value: "cyan", label: "Arctic Cyan", hint: "Crisp cyan telemetry connector line" },
    StudioOption { value: "amber", label: "Amber Forge", hint: "Warm amber connector line" },
    StudioOption { value: "custom", label: "Custom Hex", hint: "Use your custom picked hex color for the tree rail line" },
];

pub(crate) const OPT_CHATCN_TOOL_BASH_VARIANT: &[StudioOption] = &[
    StudioOption { value: "chatcn", label: "ChatCN Tool Bash", hint: "ChatCN shell command header with cwd, exit badge & ANSI output (Default)" },
    StudioOption { value: "aui_terminal_block", label: "Assistant-UI Terminal Block", hint: "Assistant-UI elements/terminal-block with ANSI syntax output, exit status & copy" },
    StudioOption { value: "kokonut_terminal", label: "KokonutUI AI Terminal", hint: "KokonutUI terminal surface with command strip, exit pill & copy button" },
];

pub(crate) const OPT_CHATCN_TOOL_CODE_EXEC_VARIANT: &[StudioOption] = &[
    StudioOption { value: "chatcn", label: "ChatCN Code Exec Drawer", hint: "Clean sandboxed script drawer showing language, script, stdout & return value (Default)" },
    StudioOption { value: "chatcn_card", label: "Framed Code Exec Drawer", hint: "Framed sandboxed script drawer card with language tag, stdout & return value" },
    StudioOption { value: "aui_code_runner", label: "Assistant-UI Code Runner", hint: "Assistant-UI sandboxed script execution runner with code block & stdout output" },
];

pub(crate) const OPT_TOOL_FILE_READ_DRAWER: &[StudioOption] = &[
    StudioOption { value: "code_gutter", label: "Syntax Gutter Preview", hint: "Line-numbered code gutter preview drawer (Default)" },
    StudioOption { value: "compact_lines", label: "Compact Condensed", hint: "Tighter monospace line density for scanning large files" },
    StudioOption { value: "framed_surface", label: "Framed Inset Card", hint: "Hairline-bordered elevated card around the file code preview" },
    StudioOption { value: "plain_raw", label: "Plain Unframed", hint: "Transparent flush code surface with zero inset background" },
];

pub(crate) const OPT_TOOL_SEARCH_CODE_DRAWER: &[StudioOption] = &[
    StudioOption { value: "grouped_matches", label: "Grouped File Matches", hint: "Grouped per-file code search match list with line highlights (Default)" },
    StudioOption { value: "compact_list", label: "Compact Match List", hint: "High-density single-line path & match rows" },
    StudioOption { value: "framed_cards", label: "Framed Match Cards", hint: "Hairline-bordered elevated surface around grouped search hits" },
    StudioOption { value: "plain_raw", label: "Plain Unframed", hint: "Quiet transparent match list without background fill" },
];

pub(crate) const OPT_TOOL_BROWSER_DRAWER: &[StudioOption] = &[
    StudioOption { value: "timeline_viewport", label: "Action Timeline & Viewport", hint: "Step-by-step browser action timeline with viewport preview (Default)" },
    StudioOption { value: "compact_steps", label: "Compact Step Trail", hint: "Condensed step list for multi-step navigation sequences" },
    StudioOption { value: "framed_viewport", label: "Framed Browser Card", hint: "Hairline-bordered elevated card around browser steps & viewport" },
    StudioOption { value: "plain_raw", label: "Plain Unframed", hint: "Quiet transparent browser action log" },
];

pub(crate) const OPT_TOOL_FALLBACK_DRAWER: &[StudioOption] = &[
    StudioOption { value: "structured_fields", label: "Structured Summary", hint: "Clean field-list summary with raw JSON toggle for memory, MCP & generic tools (Default)" },
    StudioOption { value: "compact_kv", label: "Compact Key-Value", hint: "Tight monospace key-value rows for high-density I/O inspection" },
    StudioOption { value: "framed_io", label: "Framed I/O Card", hint: "Hairline-bordered elevated card wrapping tool inputs & outputs" },
    StudioOption { value: "plain_raw", label: "Plain Unframed", hint: "Quiet transparent I/O block without inset boxes" },
];

pub(crate) const OPT_CHATCN_WEB_SEARCH_VARIANT: &[StudioOption] = &[
    StudioOption { value: "chatcn", label: "ChatCN Tool Web Search", hint: "ChatCN query row & expandable search result tiles (Default)" },
    StudioOption { value: "aui_web_search", label: "Assistant-UI Web Search", hint: "Assistant-UI elements/web-search query badge & structured link results" },
    StudioOption { value: "rareui_web_search", label: "RareUI Web Search", hint: "RareUI globe progress ring, overlapping favicon stack & source cards" },
];

pub(crate) const OPT_AGENT_TREE_DENSITY: &[StudioOption] = &[
    StudioOption { value: "compact", label: "Compact", hint: "Tighter row spacing for long multi-step traces" },
    StudioOption { value: "balanced", label: "Balanced", hint: "Comfortable default rhythm between thought and tool steps" },
    StudioOption { value: "spacious", label: "Spacious", hint: "Airy vertical breathing room per execution row" },
];

pub(crate) const OPT_WORKED_FOR_STYLE: &[StudioOption] = &[
    StudioOption { value: "minimal", label: "Minimal Line", hint: "Quiet chevron + 'Worked for 14s · summary' inline row (Default)" },
    StudioOption { value: "icon_shimmer", label: "Sparkle Icon + Shimmer", hint: "Subtle animated sparkle icon with gentle kinetic hover sheen across the summary line" },
    StudioOption { value: "pulse_chevron", label: "Live Beacon & Glide", hint: "Animated soft accent check ring with gliding chevron reveal" },
    StudioOption { value: "timeline_spark", label: "Timeline Trace Node", hint: "Animated branching trace icon anchored beside the completed duration summary" },
    StudioOption { value: "sliding_badge", label: "Kinetic Icon Slide", hint: "Spring-animated layered badge icon sliding crisply on hover and expand" },
];

pub(crate) const OPT_WORKED_FOR_LABEL_PRESET: &[StudioOption] = &[
    StudioOption { value: "worked_for", label: "Worked for", hint: "Classic 'Worked for 14s' disclosure wording (Default)" },
    StudioOption { value: "completed_in", label: "Completed in", hint: "Clean outcome-oriented 'Completed in 14s'" },
    StudioOption { value: "crafted_in", label: "Crafted in", hint: "Atelier editorial 'Crafted in 14s'" },
    StudioOption { value: "solved_in", label: "Solved in", hint: "Direct problem-solving 'Solved in 14s'" },
    StudioOption { value: "engineered_in", label: "Engineered in", hint: "Technical builder 'Engineered in 14s'" },
    StudioOption { value: "processed_in", label: "Processed in", hint: "Systems telemetry 'Processed in 14s'" },
    StudioOption { value: "custom", label: "Custom Word", hint: "Write your own custom prefix phrase below" },
];

pub(crate) const OPT_AGENT_ACTIVITY_LABEL_PRESET: &[StudioOption] = &[
    StudioOption { value: "agent_activity", label: "Agent Activity", hint: "Default 'Agent Activity' drawer header label (Default)" },
    StudioOption { value: "tool_trace", label: "Tool Trace", hint: "Concise developer 'Tool Trace' label" },
    StudioOption { value: "execution_log", label: "Execution Log", hint: "Structured 'Execution Log' label" },
    StudioOption { value: "actions_taken", label: "Actions Taken", hint: "Human-friendly 'Actions Taken' label" },
    StudioOption { value: "steps_run", label: "Steps Run", hint: "Minimal 'Steps Run' label" },
    StudioOption { value: "workbench", label: "Workbench", hint: "Studio craft 'Workbench' label" },
    StudioOption { value: "custom", label: "Custom Word", hint: "Write your own custom Agent Activity label below" },
];

pub(crate) const OPT_WORKED_FOR_GROUP_STYLE: &[StudioOption] = &[
    StudioOption { value: "card", label: "Structured Box", hint: "Subtle bordered surface box with icon, badge & chevron (Default)" },
    StudioOption { value: "minimal", label: "Minimal Line", hint: "Clean borderless inline toggle row expanding the scrollable stream below" },
    StudioOption { value: "pill", label: "Compact Pill", hint: "Rounded capsule trigger expanding the scrollable drawer underneath" },
    StudioOption { value: "accent_rail", label: "Accent Left Rail", hint: "Crisp 2px global-accent vertical bar framing header and scrollable drawer" },
    StudioOption { value: "glass", label: "Subtle Glass", hint: "Translucent elevated glass surface with crisp hairline edge" },
];

pub(crate) const OPT_WORKED_FOR_ACTIVITY_STYLE: &[StudioOption] = &[
    StudioOption { value: "card", label: "Structured Box", hint: "Subtle bordered surface box with icon, step count & chevron (Default)" },
    StudioOption { value: "beui_ran_tools", label: "BeUI \"Ran N tools\"", hint: "BeUI Agent Activity collapsible trigger showing \"Ran N tools\" + elapsed duration" },
    StudioOption { value: "kokonut_used_tools", label: "KokonutUI \"Used N tools\"", hint: "KokonutUI overlapping circular tool icon stack + \"Used N tools\" summary trigger" },
    StudioOption { value: "chatcn_trace_group", label: "ChatCN Trace Group", hint: "Collapsible ChatCN trace summary header showing tool span count & cumulative latency" },
    StudioOption { value: "shadcn_trace", label: "shadcn Trace Card", hint: "Structured New-York collapsible trace header with span pill & status indicator" },
    StudioOption { value: "aui_tool_timeline", label: "Assistant-UI Tool Timeline", hint: "Assistant-UI timeline summary header with live pulse marker & step count" },
    StudioOption { value: "aui_run_activity", label: "Assistant-UI Run Activity", hint: "Assistant-UI run activity log header with badge counter & elapsed clock" },
    StudioOption { value: "minimal", label: "Minimal Line", hint: "Clean borderless inline toggle row expanding the scrollable tool feed below" },
    StudioOption { value: "pill", label: "Compact Pill", hint: "Rounded capsule trigger expanding the scrollable tool drawer underneath" },
    StudioOption { value: "accent_rail", label: "Accent Left Rail", hint: "Crisp 2px global-accent vertical bar framing header and scrollable tool drawer" },
    StudioOption { value: "glass", label: "Subtle Glass", hint: "Translucent elevated glass surface with crisp hairline edge" },
];

pub(crate) const OPT_CHATCN_THINKING_VARIANT: &[StudioOption] = &[
    StudioOption { value: "label", label: "Shimmer Sweep", hint: "Quiet shimmering `Thinking` text sweep (Default)" },
    StudioOption { value: "rareui_icon_shimmer", label: "RareUI Animated Icon + Shimmer", hint: "RareUI spring-morphing SVG phase icon paired with shimmering label (no matrix dots)" },
    StudioOption { value: "icon_only_phase", label: "Animated Phase Icon Only", hint: "Minimal animated phase icon glyph alone — replaces matrix loaders with expressive status icons" },
    StudioOption { value: "beui_shimmer", label: "BeUI Text Shimmer", hint: "BeUI animated kinetic light sweep across thinking text" },
    StudioOption { value: "ai_elements_shimmer", label: "AI Elements Shimmer", hint: "shadcn/ui AI Elements high-contrast linear gradient text shimmer" },
    StudioOption { value: "transitions_thinking_states", label: "Transitions.dev Blur-Swap", hint: "Smooth cross-blur vertical phrase swap (`Thinking…` → `Analyzing…`)" },
    StudioOption { value: "timer", label: "Shimmer + Live Timer", hint: "Shimmering thinking label paired with a live tabular seconds clock" },
    StudioOption { value: "pulse_glow", label: "Soft Accent Pulse", hint: "Gentle breathing theme-accent typography for quiet thinking cues" },
    StudioOption { value: "wave_bounce", label: "Kinetic Letter Wave", hint: "Staggered vertical wave lift rippling cleanly across each letter" },
    StudioOption { value: "blur_focus", label: "Optical Blur Focus", hint: "Thinking text breathes smoothly between soft optical blur and razor focus" },
    StudioOption { value: "gradient_accent", label: "Accent Liquid Flow", hint: "Continuous theme-accent liquid gradient flowing across the thinking label" },
];

pub(crate) const OPT_CHATCN_THINKING_LOADER_STYLE: &[StudioOption] = &[
    StudioOption { value: "matrix_adaptive", label: "Matrix Dots (Phase Adaptive)", hint: "Unified Transitions.dev 4×4 Matrix Dot Loader switching Scan, Orbit, Twinkle & Pulse automatically per live work phase (Default)" },
    StudioOption { value: "rareui_animated_icon", label: "RareUI Animated Phase Icon", hint: "RareUI spring-animated SVG sparkle, magnifier, telemetry bars & pen icons per work phase" },
    StudioOption { value: "zenko_themed_icon", label: "Global Icon Pack (Animated)", hint: "RareUI-style kinetic spring animations rendered with your active Global Icon Family for each live work phase" },
    StudioOption { value: "beui_progress", label: "BeUI Agent Progress (Adaptive)", hint: "BeUI animated 3×3 matrix with distinct phase-adaptive wave, spiral, radar & ripple choreography + live timer" },
    StudioOption { value: "knowns_agent_loader", label: "Knowns-UI Agent Loader", hint: "Knowns-UI phase-reactive precision orbital ring & twin-satellite agent loader" },
    StudioOption { value: "dissolve_thinking_orb", label: "Dissolve-UI Thinking Orb", hint: "Dissolve-UI soft organic dissolving aura orb adapting cadence & breathing depth per agent phase" },
    StudioOption { value: "phase_icon_pulse", label: "Contextual Phase Icon", hint: "Active icon-pack glyph softly morphing and breathing for each live phase" },
    StudioOption { value: "easeui_pixel_loader", label: "EaseUI Pixel Grid", hint: "EaseUI crisp animated monochrome/accent pixel loader" },
    StudioOption { value: "aui_loading_dots", label: "Assistant-UI Dots", hint: "Assistant-UI rhythmic 3-dot generation loader" },
    StudioOption { value: "aui_loading_squares", label: "Assistant-UI Squares", hint: "Assistant-UI geometric square pulse loader" },
    StudioOption { value: "beui_dot_matrix", label: "BeUI Dot Matrix", hint: "BeUI 3×3 diagonal shimmering dot matrix" },
    StudioOption { value: "beui_bars", label: "BeUI Equalizer Bars", hint: "BeUI kinetic vertical equalizer bars" },
    StudioOption { value: "beui_dots", label: "BeUI Bouncing Dots", hint: "BeUI rhythmic 3-dot pulse" },
    StudioOption { value: "beui_helix", label: "BeUI Helix", hint: "BeUI twin-strand DNA helix motion loader" },
    StudioOption { value: "beui_spinner", label: "BeUI Arc Spinner", hint: "Clean precision ring spinner" },
    StudioOption { value: "none", label: "None (Text Only)", hint: "Hide loader glyph completely" },
];

pub(crate) const OPT_THINKING_ORB_STATE: &[StudioOption] = &[
    StudioOption { value: "auto", label: "Auto (Match Live Phase)", hint: "Automatically adapts orb geometry to the active live agent phase (Default)" },
    StudioOption { value: "working", label: "Working", hint: "Orbital sweeping arc with pulsing core" },
    StudioOption { value: "searching", label: "Searching", hint: "Radar sweep scanning across concentric rings" },
    StudioOption { value: "solving", label: "Solving", hint: "Interlocking hexagonal & triangular solver nodes" },
    StudioOption { value: "listening", label: "Listening", hint: "Responsive 5-bar acoustic waveform" },
    StudioOption { value: "connecting", label: "Connecting", hint: "Dual endpoint sync pulse bridge" },
    StudioOption { value: "weaving", label: "Weaving", hint: "Tri-axis orbital ribbon weave" },
    StudioOption { value: "composing", label: "Composing", hint: "Fluid cursive wave & active tip beacon" },
    StudioOption { value: "breathing", label: "Breathing", hint: "Calm meditative halo pulse" },
    StudioOption { value: "shaping", label: "Shaping", hint: "Rotating faceted geometry frame" },
];

pub(crate) const OPT_LOADER_SPEED: &[StudioOption] = &[
    StudioOption { value: "fast", label: "Fast (800ms)", hint: "Snappy, high-energy animation cadence" },
    StudioOption { value: "normal", label: "Balanced (1200ms)", hint: "Default Transitions.dev studio cadence" },
    StudioOption { value: "calm", label: "Calm (1800ms)", hint: "Slow, meditative breathing tempo" },
];

pub(crate) const OPT_THINKING_LOADER_DOT_TONE: &[StudioOption] = &[
    StudioOption { value: "theme_accent", label: "Theme Accent", hint: "Inherits your active global theme accent color (Default)" },
    StudioOption { value: "foreground", label: "Pure Ink", hint: "High-contrast monochrome ink dots matching primary text" },
    StudioOption { value: "muted", label: "Quiet Muted", hint: "Subtle low-glare neutral dots" },
    StudioOption { value: "dual_contrast", label: "Accent + Ink", hint: "Active theme accent sweeping over crisp bright-tinted resting dots" },
    StudioOption { value: "emerald", label: "Emerald", hint: "Calm emerald signal dots & progress fill" },
    StudioOption { value: "cyan", label: "Arctic Cyan", hint: "Crisp cyan telemetry dots & progress fill" },
    StudioOption { value: "amber", label: "Amber Forge", hint: "Warm amber pulse dots & progress fill" },
    StudioOption { value: "custom", label: "Custom Hex", hint: "Use your custom picked active & resting dot colors below" },
];

pub(crate) const OPT_CHATCN_REASONING_VARIANT: &[StudioOption] = &[
    StudioOption { value: "minimal", label: "Minimal Line", hint: "Quiet `Thought for 2 s >` inline chevron disclosure (Default)" },
    StudioOption { value: "inline", label: "Inline Guide", hint: "Icon trigger with vertical guide rule along expanded thoughts" },
    StudioOption { value: "card", label: "Structured Card", hint: "Self-contained collapsible reasoning container" },
    StudioOption { value: "kokonut_reasoning", label: "KokonutUI AI Reasoning", hint: "KokonutUI collapsible reasoning card with accent thought rail & timing badge" },
    StudioOption { value: "terminal_monologue", label: "Terminal Monologue", hint: "Structured monospace `$ thought` trace container with collapse toggle" },
];

pub(crate) const OPT_CHATCN_TOOL_VARIANT: &[StudioOption] = &[
    StudioOption { value: "inline", label: "Inline Row", hint: "Borderless single-line row with icon, target, duration & expandable guide (Default)" },
    StudioOption { value: "inline_run_status", label: "Inline Row + Run Status", hint: "Zenko Inline Row paired with a trailing ChatCN RunStatus pill (Working / Done / Failed + ms)" },
    StudioOption { value: "inline_aui_merged", label: "Inline + Assistant-UI Tool Call", hint: "Merged Zenko Inline Row with Assistant-UI shimmer verb, file badge, status check & chevron" },
    StudioOption { value: "inline_aui_run_status", label: "Inline + Assistant-UI + Run Status", hint: "Merged Inline + Assistant-UI header with live ChatCN RunStatus capsule & tabular latency at the trailing end" },
    StudioOption { value: "beui_aui_merged", label: "BeUI + Assistant-UI Tool Call", hint: "Merged BeUI tactile icon tile & hover row with Assistant-UI running/check badge & chevron" },
    StudioOption { value: "beui_aui_run_status", label: "BeUI + Assistant-UI + Run Status", hint: "Merged BeUI + Assistant-UI card header with trailing ChatCN RunStatus telemetry badge & timing" },
    StudioOption { value: "card", label: "Card", hint: "Structured collapsible container per tool call" },
    StudioOption { value: "aui_tool_call", label: "Assistant-UI Tool Call", hint: "Assistant-UI elements/tool-call expandable request/result execution row" },
    StudioOption { value: "ai_elements_tool", label: "AI Elements Tool", hint: "shadcn/ui AI Elements collapsible tool header with status badge, Parameters & Result" },
    StudioOption { value: "beui_tool_result", label: "BeUI Tool Result", hint: "BeUI structured tool result disclosure header with syntax-highlighted output" },
    StudioOption { value: "beautifului_tool_chips", label: "BeautifulUI Tool Chips", hint: "beautifului.dev compact tool-call rows & inline file-diff chips" },
    StudioOption { value: "easeui_tool_chip", label: "EaseUI Tool Chip", hint: "EaseUI compact status pill badge for concise tool invocations" },
    StudioOption { value: "reactbits_call_chip", label: "React Bits CallChip", hint: "React Bits Micro inline tool-call chip with horizontal fill-wipe, live tabular ms timer, accent completion wash & error shake" },
];

pub(crate) const OPT_CHATCN_TOOL_STATUS_STYLE: &[StudioOption] = &[
    StudioOption { value: "duration_check", label: "Duration + Check (Default)", hint: "Clean tabular latency (`412ms`) paired with theme-accent checkmark or pulsing live dot" },
    StudioOption { value: "reactbits_status_mark", label: "React Bits StatusMark", hint: "React Bits Micro 18px circular SVG glyph morphing in place: idle ring → spinning circular arc → drawn check or error cross" },
    StudioOption { value: "reactbits_call_chip", label: "React Bits CallChip Pill", hint: "Compact React Bits Micro trailing pill with horizontal fill-wipe, live ms readout, clean accent wash or error shake" },
    StudioOption { value: "chatcn_run_status", label: "ChatCN RunStatus Badge", hint: "Tinted RunStatus capsule (`Working · 1.2s`, `Done · 412ms`, `Failed`) with animated swap glyph" },
    StudioOption { value: "chatcn_run_status_plain", label: "ChatCN RunStatus Plain", hint: "Borderless inline RunStatus glyph, state label & tabular timing" },
    StudioOption { value: "status_pill", label: "Tinted Status Pill", hint: "Compact bordered pill combining circular status glyph and tabular latency" },
    StudioOption { value: "dot_duration", label: "Status Dot + Latency", hint: "Minimal glowing accent/destructive status dot paired with quiet monospace latency" },
    StudioOption { value: "duration_only", label: "Duration Only", hint: "Quiet tabular monospace execution latency (`412ms`) with no trailing icon" },
    StudioOption { value: "hidden", label: "Hidden", hint: "Hide the trailing status & duration indicator on tool header rows" },
];

pub(crate) const OPT_CHATCN_RUN_STATUS_VARIANT: &[StudioOption] = &[
    StudioOption { value: "plain", label: "Plain Shimmer", hint: "Quiet shimmering phase verb + elapsed seconds (`Thinking`, `Planning`, `Editing`, `Writing`) (Default)" },
    StudioOption { value: "transitions_states", label: "Transitions.dev Blur-Swap Vertical", hint: "Smooth vertical cross-blur phrase swap across live agent phases (loader separated)" },
    StudioOption { value: "transitions_slide_swap", label: "Transitions.dev Horizontal Slide-Swap", hint: "Crisp horizontal glide + optical blur swap as the agent transitions phases" },
    StudioOption { value: "transitions_fade_scale", label: "Transitions.dev Focus-Scale Swap", hint: "Subtle depth zoom & optical focus reveal for calm status transitions" },
    StudioOption { value: "word_flip", label: "Kinetic Word Flip", hint: "3D-inspired vertical word flip cycling live phases cleanly in place" },
    StudioOption { value: "beui_reasoning_cascade", label: "BeUI Reasoning — Cascade", hint: "BeUI cascading phrase transitions across active agent states (moved from Thinking Style)" },
    StudioOption { value: "beui_reasoning_swap", label: "BeUI Reasoning — Swap", hint: "BeUI spring-eased upward phrase swap for crisp live status cues" },
    StudioOption { value: "beui_reasoning_scramble", label: "BeUI Reasoning — Scramble", hint: "BeUI kinetic character-scramble decode between live agent states" },
    StudioOption { value: "rareui_ai_status", label: "RareUI AI Status", hint: "RareUI spring-morphing animated SVG phase icon, shimmer label & live timer" },
];

pub(crate) const OPT_AGENT_PHASE_VOCABULARY: &[StudioOption] = &[
    StudioOption { value: "zenko_default", label: "Zenko Crisp", hint: "Thinking · Planning · Searching · Reading · Editing · Running · Analyzing · Writing (Default)" },
    StudioOption { value: "atelier_craft", label: "Atelier & Craft", hint: "Pondering · Sketching · Scouting · Perusing · Sculpting · Forging · Distilling · Composing" },
    StudioOption { value: "systems_ops", label: "Systems Telemetry", hint: "Reasoning · Architecting · Indexing · Inspecting · Patching · Executing · Profiling · Streaming" },
    StudioOption { value: "zen_minimal", label: "Zen Minimal", hint: "Focusing · Mapping · Seeking · Reviewing · Refining · Verifying · Weighing · Drafting" },
    StudioOption { value: "spark_playful", label: "Playful & Expressive", hint: "Noodling · Plotting · Spelunking · Skimming · Tinkering · Crunching · Decoding · Storytelling" },
    StudioOption { value: "custom", label: "Custom Words", hint: "Define your own custom unique words for Thinking, Planning, Searching, Reading, Editing, Running & Writing" },
];

pub(crate) const OPT_STREAMING_CARET_STYLE: &[StudioOption] = &[
    StudioOption { value: "pulse_dot", label: "Pulse Dot (ChatGPT)", hint: "Soft breathing circular dot trailing live streamed prose (Default)" },
    StudioOption { value: "vertical_beam", label: "Vertical Beam (Claude)", hint: "Crisp accent vertical cursor blinking cleanly at the trailing edge" },
    StudioOption { value: "terminal_block", label: "Terminal Block", hint: "Classic solid monospace block cursor for technical streams" },
    StudioOption { value: "accent_bar", label: "Rounded Accent Pill", hint: "Glowing vertical rounded pill bar tinted with active theme accent" },
    StudioOption { value: "orb_spark", label: "Accent Halo Spark", hint: "Mini luminous accent spark radiating a soft micro-halo" },
    StudioOption { value: "underscore_blink", label: "Baseline Underscore", hint: "Minimalist terminal `_` blinking underscore beneath the line" },
    StudioOption { value: "gradient_pill", label: "Liquid Gradient Bar", hint: "Animated accent-to-foreground flowing capsule at the stream tip" },
];

pub(crate) const OPT_READ_ALOUD_VARIANT: &[StudioOption] = &[
    StudioOption { value: "icon_button", label: "Icon Button", hint: "Clean compact speaker icon toggle inside turn footer (Default)" },
    StudioOption { value: "pill_player", label: "Capsule Pill", hint: "Bordered capsule pill with speaker glyph & `Listen` label" },
    StudioOption { value: "waveform_mini", label: "Mini Waveform", hint: "Animated 3-bar accent audio equalizer while speaking" },
    StudioOption { value: "minimal_label", label: "Quiet Text Link", hint: "Borderless text + icon playback trigger blending into telemetry" },
];

pub(crate) const OPT_PROMPT_ATTACH_VARIANT: &[StudioOption] = &[
    StudioOption { value: "ghost_icon", label: "Ghost Icon", hint: "Minimal borderless icon trigger blending cleanly into the toolbar (Default)" },
    StudioOption { value: "accent_soft", label: "Accent Soft Circle", hint: "Subtle theme-accent tinted circular icon trigger" },
    StudioOption { value: "soft_square", label: "Soft Surface Square", hint: "Compact rounded square icon trigger with quiet surface fill" },
    StudioOption { value: "outline_circle", label: "Hairline Circle", hint: "Crisp hairline-outlined circular icon button" },
];

pub(crate) const OPT_PROMPT_ATTACH_ICON: &[StudioOption] = &[
    StudioOption { value: "paperclip", label: "Paperclip", hint: "Classic attachment paperclip icon (Default)" },
    StudioOption { value: "plus", label: "Plus (+)", hint: "Clean minimalist plus button to add files or context" },
    StudioOption { value: "folder_plus", label: "Folder Plus", hint: "Workspace folder + add icon for browsing project files" },
    StudioOption { value: "upload", label: "Upload Arrow", hint: "Direct upload arrow icon for images and documents" },
    StudioOption { value: "at_sign", label: "@ Context", hint: "Direct @ mention glyph for skills, memories & files" },
    StudioOption { value: "file_plus", label: "File Plus", hint: "Document + add icon for staging files & screenshots" },
];

pub(crate) const OPT_PROMPT_ATTACH_MENU_STYLE: &[StudioOption] = &[
    StudioOption { value: "minimal_icons", label: "Minimal + Icons", hint: "Ultra-clean single-line vertical menu with crisp icons, quiet inline search & icon @context row" },
    StudioOption { value: "workbench", label: "Workspace Workbench", hint: "Structured 2-column upload buttons, All/Files/Folders browser & @context chip footer (Default)" },
    StudioOption { value: "compact_rail", label: "Compact Icon Rail", hint: "Slim horizontal icon action bar with dense single-line workspace rows & compact @context strip" },
    StudioOption { value: "command_sheet", label: "Command Palette Sheet", hint: "Search-first command sheet filtering workspace files, upload triggers & @context mentions cleanly" },
    StudioOption { value: "floating_cards", label: "Tactile Action Cards", hint: "Paired icon action cards with subtitles, recessed workspace list & segmented @context pills" },
];

pub(crate) const OPT_MODEL_EFFORT_DISPLAY: &[StudioOption] = &[
    StudioOption { value: "hidden", label: "Hidden (Default)", hint: "Show only the model name on the button — hide Fast / Auto / High badge completely" },
    StudioOption { value: "icon_only", label: "Icon Only", hint: "Show only the compact effort signal icon without text labels" },
    StudioOption { value: "icon_and_label", label: "Icon & Label", hint: "Show both effort signal bars and the mode text (e.g. Fast, High)" },
];

pub(crate) const OPT_EMPTY_GREETING_MODE: &[StudioOption] = &[
    StudioOption { value: "default", label: "Default Greeting", hint: "Classic Zenko 'What are we building?' welcome prompt" },
    StudioOption { value: "time_of_day", label: "Time-Aware Greeting", hint: "Automatically adapts: Good morning / Good afternoon / Good evening / Working late" },
    StudioOption { value: "persona_adaptive", label: "AI Persona & User Adaptive", hint: "Dynamically greets using your USER.md profile, SOUL.md persona & active work — editable by Zenko" },
    StudioOption { value: "personal_welcome", label: "Welcome Back", hint: "Warm 'Welcome back' workspace greeting (pairs cleanly with your name)" },
    StudioOption { value: "minimal_focus", label: "Minimal Focus", hint: "Quiet understated 'Where should we start?' heading" },
    StudioOption { value: "custom", label: "Custom Text", hint: "Write your own greeting headline & subtitle (supports {name} & {time_greeting})" },
];

pub(crate) const OPT_EMPTY_SUBTITLE_VARIANT: &[StudioOption] = &[
    StudioOption { value: "classic", label: "Classic Muted", hint: "Clean single-line descriptive subtitle beneath the greeting (Default)" },
    StudioOption { value: "persona_dynamic", label: "AI Persona Brief", hint: "Live subtitle shaped by Zenko's SOUL.md persona, USER.md & active session context" },
    StudioOption { value: "minimal_mono", label: "Minimal Mono", hint: "Crisp architectural monospace subline with subtle spacing" },
    StudioOption { value: "status_pill", label: "Status Capsule", hint: "Subtle hairline pill badge with a quiet live accent dot" },
    StudioOption { value: "editorial_italic", label: "Editorial Whisper", hint: "Soft italicized serif/editorial tagline with generous tracking" },
    StudioOption { value: "rotating_hints", label: "Cycling Capabilities", hint: "Calmly cycles through short contextual workflow prompts" },
    StudioOption { value: "hidden", label: "Hidden", hint: "Hide the subtitle completely for an ultra-minimal empty canvas" },
];

pub(crate) const OPT_EMPTY_GREETING_ANIMATION: &[StudioOption] = &[
    StudioOption { value: "none", label: "Static (Default)", hint: "Clean instant entrance without kinetic text choreography" },
    StudioOption { value: "breeze_shapeshift", label: "Breeze Shapeshift", hint: "@breeze/shapeshift geometric glyph morphing cleanly into the greeting headline" },
    StudioOption { value: "breeze_swarm", label: "Breeze Swarm", hint: "@breeze/swarm characters converging smoothly from subtle scattered micro-offsets" },
    StudioOption { value: "breeze_blur_reveal", label: "Breeze Blur Reveal", hint: "@breeze/blur-reveal optical focus glide from soft bokeh blur to razor clarity" },
    StudioOption { value: "breeze_blueprint", label: "Breeze Blueprint", hint: "@breeze/blueprint architectural hairline sweep settling from draft wireframe into prose" },
    StudioOption { value: "breeze_resolve", label: "Breeze Resolve", hint: "@breeze/resolve algorithmic character decryption resolving left-to-right" },
    StudioOption { value: "breeze_roll_reveal", label: "Breeze Roll Reveal", hint: "@breeze/roll-reveal vertical odometer slot-reveal inside masked typography lines" },
    StudioOption { value: "breeze_typewriter", label: "Breeze Typewriter", hint: "@breeze/typewriter rhythmic tactile typing reveal with subtle theme-accent cursor" },
];

pub(crate) const OPT_FABRIKIT_MORE_TRIGGER_STYLE: &[StudioOption] = &[
    StudioOption { value: "corner_dots", label: "Corner Triangle Dots (Default)", hint: "Subtle 3-dot triangular corner grip resting cleanly in the bottom-right corner" },
    StudioOption { value: "minimal_pill", label: "Horizontal Ellipsis Pill", hint: "Quiet horizontal 3-dot pill button blending seamlessly into the composer strip" },
    StudioOption { value: "soft_circle", label: "Soft Circle Dots", hint: "Circular hairline button framing three minimal horizontal dots" },
    StudioOption { value: "vertical_dots", label: "Vertical Kebab Dots", hint: "Compact vertical 3-dot kebab icon button for tight composer bars" },
    StudioOption { value: "accent_chip", label: "Accent More Chip", hint: "Subtle theme-accent tinted pill with 3 dots & More cue" },
    StudioOption { value: "icon_sliders", label: "Icon · Sliders", hint: "Clean themed sliders icon button opening Permission Mode & ZMode controls" },
    StudioOption { value: "icon_sparkles", label: "Icon · Sparkles", hint: "Expressive themed sparkle icon button for composer mode controls" },
    StudioOption { value: "icon_command", label: "Icon · Command", hint: "Architectural command glyph trigger for compact developer workflows" },
    StudioOption { value: "ascii_dots", label: "ASCII · [::]", hint: "Retro monospace ASCII bracket matrix trigger [::]" },
    StudioOption { value: "ascii_menu", label: "ASCII · [≡]", hint: "Minimal monospace ASCII drawer bracket trigger [≡]" },
    StudioOption { value: "ascii_caret", label: "ASCII · ^··", hint: "Compact upward-caret ASCII popover cue ^··" },
    StudioOption { value: "kaomoji_spark", label: "Kaomoji · (･ω･)", hint: "Playful minimal Japanese kaomoji trigger (･ω･)" },
    StudioOption { value: "kaomoji_wink", label: "Kaomoji · (•‿•)", hint: "Friendly calm kaomoji smile trigger (•‿•)" },
    StudioOption { value: "kaomoji_fox", label: "Kaomoji · ฅ^•ﻌ•^ฅ", hint: "Signature Zenko fox kaomoji trigger ฅ^•ﻌ•^ฅ" },
];

pub(crate) const OPT_FABRIKIT_MORE_MENU_STYLE: &[StudioOption] = &[
    StudioOption { value: "clean_stack", label: "Clean Minimal Stack (Default)", hint: "Airy single-column list for Permission Mode & ZMode with crisp hover rows" },
    StudioOption { value: "compact_cards", label: "Compact Action Cards", hint: "Structured recessed mini-cards separating Permission Mode & ZMode clearly" },
    StudioOption { value: "segmented_drawer", label: "Inline Segmented Drawer", hint: "Direct inline one-click Permission & ZMode chips right inside the popover — zero submenu clicks" },
];

pub(crate) const OPT_TRIGGER_DISPLAY_MODE: &[StudioOption] = &[
    StudioOption { value: "full", label: "Full Button", hint: "Always display icon and label inside the composer toolbar (Default)" },
    StudioOption { value: "icon_hover_expand", label: "Icon → Expand on Hover", hint: "Compact icon at rest; smoothly expands to the full button on hover so you can inspect and open its menu" },
    StudioOption { value: "icon_only", label: "Minimal Icon Only", hint: "Always compact icon-only trigger with a hover tooltip hint" },
];

pub(crate) const OPT_STARTER_SUGGESTIONS_MODE: &[StudioOption] = &[
    StudioOption { value: "smart_resume", label: "Smart Resume (Default)", hint: "Automatically surfaces Continue last chat, recent project, and last research starters" },
    StudioOption { value: "workspace_defaults", label: "Workspace Actions", hint: "Classic fixed workspace starters (Inspect workspace, git status, memories, plan)" },
];

pub(crate) const OPT_PROMPT_PERMISSION_VARIANT: &[StudioOption] = &[
    StudioOption { value: "chatcn_dropdown", label: "ChatCN Trigger", hint: "Clean ghost icon + active permission mode label (Default)" },
    StudioOption { value: "compact_pill", label: "Hairline Pill", hint: "Bordered rounded pill with subtle surface fill" },
    StudioOption { value: "outline_chip", label: "Mono Outline Chip", hint: "Crisp architectural monospace permission badge" },
    StudioOption { value: "accent_badge", label: "Accent Status Pill", hint: "Soft accent-tinted badge highlighting active execution autonomy" },
    StudioOption { value: "glass_chip", label: "Frosted Glass", hint: "Translucent blurred glass capsule inheriting theme tokens" },
    StudioOption { value: "soft_pill", label: "Soft Surface Pill", hint: "Borderless soft card pill with quiet hover lift" },
    StudioOption { value: "minimal_dot", label: "Status Dot Bare", hint: "Minimal icon + active dot with zero chrome" },
    StudioOption { value: "icon_circle", label: "Minimal Circle Icon", hint: "Compact circular icon-first button ideal for tight composers" },
];

pub(crate) const OPT_CHATCN_PROMPT_CARD_VARIANT: &[StudioOption] = &[
    StudioOption { value: "chatgpt_canvas", label: "Canvas Card", hint: "Elevated theme surface card with muted title header, one-click Copy & Fullscreen Expand modal (Default)" },
    StudioOption { value: "obsidian_framed", label: "Framed Header Bar", hint: "Structured prompt sheet with subtle header divider, document icon, word count & Copy / Expand actions" },
    StudioOption { value: "editorial_sheet", label: "Editorial Accent Rail", hint: "Refined surface panel framed by a crisp 2px global-accent left rail and quiet top-right actions" },
    StudioOption { value: "minimal_hairline", label: "Minimal Hairline", hint: "Low-chrome transparent hairline frame with inline title and understated Copy / Expand icon pills" },
    StudioOption { value: "accent_tinted", label: "Soft Accent Canvas", hint: "Gently theme-accent-tinted prompt canvas with subtle prompt badge and tactile Copy / Expand controls" },
    StudioOption { value: "mono_spec", label: "Mono Spec Sheet", hint: "Technical prompt-specification frame with uppercase mono metadata bar and clean prose body" },
];

pub(crate) const OPT_CHATCN_ZCRAFT_CARD_VARIANT: &[StudioOption] = &[
    StudioOption { value: "chatgpt_minimal", label: "Minimal File Card", hint: "ChatGPT-inspired compact surface card: format icon left, clean filename, subtle download icon right (Default)" },
    StudioOption { value: "soft_pill", label: "Soft Pill", hint: "Borderless rounded surface pill with tactile hover elevation and quiet right download icon" },
    StudioOption { value: "hairline_row", label: "Hairline Row", hint: "Ultra-quiet transparent row framed by a crisp 1px hairline border" },
    StudioOption { value: "accent_rail", label: "Editorial Accent Rail", hint: "Minimal document card accented by a crisp 2px global-accent left rail" },
];

pub(crate) const OPT_CHATCN_ZCRAFT_ICON_STYLE: &[StudioOption] = &[
    StudioOption { value: "colored", label: "Colored Format Icons", hint: "Semantic document colors (PDF red, PPTX vermilion, DOCX blue, XLSX emerald, ZIP amber) (Default)" },
    StudioOption { value: "monochrome", label: "Monochrome Minimal", hint: "Non-colored neutral outline document icons strictly inheriting theme foreground tones" },
    StudioOption { value: "theme_accent", label: "Theme Accent", hint: "Non-colored document icons tinted solely with your active global 60/30/10 accent" },
    StudioOption { value: "soft_tile", label: "Soft Neutral Tile", hint: "Non-colored icon resting inside a subtle recessed neutral tile" },
];

pub(crate) const OPT_CHATCN_IMAGE_GEN_VARIANT: &[StudioOption] = &[
    StudioOption { value: "beui_dither", label: "beUI Dither Field", hint: "Official @beui/image-generation interactive Canvas dot-field ripple with rotating 2x2 mark and blur-to-sharp reveal (Default)" },
    StudioOption { value: "diffusion_veil", label: "Diffusion Latent Veil", hint: "Soft radial latent haze with subtle pointer-tracking accent glow that crystallizes smoothly into the image" },
    StudioOption { value: "laser_scanline", label: "Vector Scanline Sweep", hint: "Precision architectural blueprint grid with an oscillating accent laser scanner beam ideal for SVGs & diagrams" },
    StudioOption { value: "pixel_matrix", label: "Quantized Tile Matrix", hint: "Deterministic Canvas 2D harmonic mosaic tiles resolving smoothly from coarse blocks to full detail" },
    StudioOption { value: "aurora_shimmer", label: "Studio Silk Shimmer", hint: "Quiet editorial glass sheen gliding diagonally across an elevated surface frame" },
];

pub(crate) const OPT_CHATCN_VIDEO_GEN_VARIANT: &[StudioOption] = &[
    StudioOption { value: "beui_cinema_dither", label: "Cinema Dither Reel", hint: "beUI magnetic dot-field paired with film sprocket rails, live SMPTE timecode, and bottom render scrubber (Default)" },
    StudioOption { value: "filmstrip_frames", label: "Keyframes Filmstrip", hint: "Gliding cinema storyboard frames sliding past a live center playhead with ticking frame counter" },
    StudioOption { value: "timeline_waveform", label: "Studio Timeline & DSP", hint: "Pulsing studio audio waveform bars paired with dual video/audio encode progress tracks" },
    StudioOption { value: "shutter_aperture", label: "Cinema Aperture Iris", hint: "Minimal camera viewfinder with corner reticles, rotating dashed iris ring, and ENC timecode readout" },
    StudioOption { value: "scan_reel", label: "Broadcast Scanline Reel", hint: "Broadcast monitor safe-zone guide with sweeping scan beam and live progress telemetry" },
];

pub(crate) const OPT_CHATCN_MEDIA_GEN_SIZE: &[StudioOption] = &[
    StudioOption { value: "compact", label: "Compact (270px)", hint: "Tight card footprint ideal for dense engineering conversations" },
    StudioOption { value: "balanced", label: "Balanced (420px)", hint: "Comfortable widescreen canvas balancing chat prose and media previews (Default)" },
    StudioOption { value: "fluid", label: "Full Width", hint: "Spans the full assistant column width for large cinema & diagram inspection" },
];

pub(crate) const OPT_CHATCN_MEDIA_BADGE_VISIBILITY: &[StudioOption] = &[
    StudioOption { value: "hover_only", label: "Show on Hover", hint: "Keeps the canvas clean and reveals the resolution/FPS pill smoothly on hover (Default)" },
    StudioOption { value: "always", label: "Always Visible", hint: "Pins the resolution/FPS pill in the top-left corner at all times" },
    StudioOption { value: "hidden", label: "Hidden", hint: "Hides the resolution/FPS pill completely for a pure distraction-free frame" },
];

pub(crate) const OPT_CHATCN_VIDEO_PLAYER_STYLE: &[StudioOption] = &[
    StudioOption { value: "floating_pill", label: "Floating Theme Pill", hint: "Translucent 60/30/10 floating capsule dock with accent scrubber, volume & fullscreen (Default)" },
    StudioOption { value: "minimal_bar", label: "Minimal Bottom Scrim", hint: "Sleek full-width translucent gradient scrim anchored neatly to the bottom edge" },
    StudioOption { value: "cinema_dock", label: "Cinema Studio Dock", hint: "Dedicated elevated transport bar docked cleanly below the video frame with zero frame overlap" },
];

pub(crate) const OPT_PREVIEW_SIDEBAR_SHELL: &[StudioOption] = &[
    StudioOption { value: "attached_split", label: "Attached Split", hint: "Claude-Artifacts-style flush split panel framed by a crisp hairline divider (Default)" },
    StudioOption { value: "floating_sheet", label: "Floating Sheet", hint: "Inset rounded preview sheet floating softly above the workspace canvas" },
    StudioOption { value: "frosted_glass", label: "Frosted Glass", hint: "Translucent theme surface with subtle backdrop blur and hairline border" },
    StudioOption { value: "minimal_canvas", label: "Minimal Canvas", hint: "Ultra-quiet low-chrome panel blending smoothly into the workspace background" },
];

pub(crate) const OPT_PREVIEW_SIDEBAR_TAB_STYLE: &[StudioOption] = &[
    StudioOption { value: "pill_tabs", label: "Pill Tabs", hint: "Clean rounded tab pills with subtle active border (Default)" },
    StudioOption { value: "underline_tabs", label: "Underline Tabs", hint: "Sharp editorial tabs marked by a crisp global-accent underline" },
    StudioOption { value: "minimal_text", label: "Minimal Text", hint: "Quiet borderless typographic tabs with clean hover contrast" },
    StudioOption { value: "compact_chips", label: "Compact Mono Chips", hint: "Dense monospace tab chips built for many simultaneously open files" },
];

pub(crate) const OPT_PREVIEW_SIDEBAR_WIDTH: &[StudioOption] = &[
    StudioOption { value: "compact", label: "Compact (38%)", hint: "Narrower split giving maximum horizontal room to Chat and main views" },
    StudioOption { value: "balanced", label: "Balanced (46%)", hint: "Balanced split ideal for slides, documents, spreadsheets, and websites (Default)" },
    StudioOption { value: "wide", label: "Wide (56%)", hint: "Generous document reading and web browsing canvas" },
];

pub(crate) const OPT_PREVIEW_SIDEBAR_ANIMATION: &[StudioOption] = &[
    StudioOption { value: "smooth_glide", label: "Smooth Glide", hint: "Silky lockstep split-width cubic-bezier glide (Default)" },
    StudioOption { value: "spring_snap", label: "Spring Snap", hint: "Responsive physical spring open & close animation" },
    StudioOption { value: "crisp_fade", label: "Crisp Fade", hint: "Fast understated opacity & subtle horizontal reveal" },
    StudioOption { value: "instant", label: "Instant", hint: "Zero motion transition for maximum snappiness" },
];

pub(crate) const OPT_PREVIEW_SIDEBAR_PAGE_BADGE: &[StudioOption] = &[
    StudioOption { value: "floating_pill", label: "Floating Pill", hint: "Frosted Slide 1 / N pill tucked in the bottom-right corner of each page (Default)" },
    StudioOption { value: "minimal_corner", label: "Minimal Corner", hint: "Quiet transparent monospace page index without pill border" },
    StudioOption { value: "hidden", label: "Hidden", hint: "Hide page and slide overlay badges completely" },
];

pub(crate) const OPT_DESKTOP_TITLEBAR_LAYOUT_MODE: &[StudioOption] = &[
    StudioOption { value: "pinned", label: "Pinned Top Bar", hint: "Full themed window bar pinned above the workspace with clean dock clearance (Default)" },
    StudioOption { value: "auto_hide", label: "Auto-Hide Top Bar", hint: "Hides the top bar automatically for full canvas height; glide cursor to the top edge to reveal" },
    StudioOption { value: "sidebar_integrated", label: "Left Sidebar Controls", hint: "Hides the full top bar and places minimal Minimize / Restore / Close controls at the top of the Left Menubar" },
];

pub(crate) const OPT_DESKTOP_TITLEBAR_STYLE: &[StudioOption] = &[
    StudioOption { value: "minimal", label: "Minimal Canvas", hint: "Seamless theme canvas strip separated by a quiet hairline bottom rule (Default)" },
    StudioOption { value: "surface_bar", label: "Elevated Surface", hint: "Solid secondary theme surface bar framing the desktop window cleanly" },
    StudioOption { value: "glass_bar", label: "Frosted Glass", hint: "Translucent blurred theme header matching Zenko's glass surfaces" },
    StudioOption { value: "accent_line", label: "Accent Hairline", hint: "Canvas-matched top bar finished with a subtle global-accent bottom edge" },
];

pub(crate) const OPT_DESKTOP_TITLEBAR_CONTROLS_STYLE: &[StudioOption] = &[
    StudioOption { value: "minimal_icons", label: "Minimal Icons", hint: "Clean theme-matched minimize, maximize/restore, and close icons (Default)" },
    StudioOption { value: "soft_pills", label: "Soft Pills", hint: "Rounded hover capsules inheriting your active theme surface and accent" },
    StudioOption { value: "bordered_keys", label: "Bordered Keys", hint: "Precision framed keycap buttons with crisp hairline borders" },
    StudioOption { value: "accent_close", label: "Accent Close", hint: "Quiet minimize/maximize icons paired with a global-accent close button" },
    StudioOption { value: "macos_dots", label: "Theme Dots", hint: "Minimalist circular window pips strictly adhering to your active 60/30/10 theme" },
];

pub(crate) const OPT_DESKTOP_TITLEBAR_CONTROLS_SIDE: &[StudioOption] = &[
    StudioOption { value: "right", label: "Right Side", hint: "Standard Linux / Windows placement (Minimize, Maximize, Close on right — Default)" },
    StudioOption { value: "left", label: "Left Side", hint: "macOS-style placement (Close, Minimize, Maximize on left; brand & zoom on right)" },
];

pub(crate) const OPT_DESKTOP_TITLEBAR_ZOOM_STYLE: &[StudioOption] = &[
    StudioOption { value: "bordered_pill", label: "Bordered Pill", hint: "Compact rounded capsule with hairline theme border (Default)" },
    StudioOption { value: "borderless", label: "Borderless", hint: "Ultra-clean zero-border inline - 100% + controls blending directly into the top bar" },
    StudioOption { value: "soft_surface", label: "Soft Capsule", hint: "Subtle borderless filled surface pill matching your active theme" },
    StudioOption { value: "minimal_ghost", label: "Quiet Ghost", hint: "Minimal percentage readout that gently reveals - / + controls on hover" },
    StudioOption { value: "segmented", label: "Segmented Micro", hint: "Precision hairline-divided - | 100% | + compact keycap strip" },
];

pub(crate) const OPT_DESKTOP_WINDOW_BORDER_STYLE: &[StudioOption] = &[
    StudioOption { value: "transparent", label: "Transparent", hint: "Clean borderless rounded outer corners with zero outline stroke (Default)" },
    StudioOption { value: "theme_subtle", label: "Theme Hairline", hint: "Ultra-subtle 1px outer hairline synced to your active theme surface border" },
    StudioOption { value: "theme_crisp", label: "Theme Crisp", hint: "Crisp 1px outer frame synced to your active theme strong border token" },
    StudioOption { value: "theme_accent", label: "Theme Accent", hint: "Subtle 1px outer edge tinted gently with your active theme accent" },
];

pub(crate) const OPT_TURN_ARTIFACT_PLACEMENT: &[StudioOption] = &[
    StudioOption { value: "agent_activity", label: "Agent Activity", hint: "Fold cleanly into the turn's Agent Activity trace like a tool call, keeping chat output uncluttered (Default)" },
    StudioOption { value: "below_markdown", label: "Below Markdown", hint: "Render as a standalone card below the assistant's Markdown reply" },
    StudioOption { value: "hidden", label: "Hidden", hint: "Do not display inline in the conversation stream" },
];

pub(crate) const OPT_CHATCN_CLARIFICATION_TRACE_STYLE: &[StudioOption] = &[
    StudioOption { value: "qa_compact", label: "Compact Q&A Trace", hint: "Clean icon row inside Agent Activity expanding into structured Question & Answer pairs (Default)" },
    StudioOption { value: "qa_minimal", label: "Minimal Inline Q → A", hint: "Ultra-quiet lineless question and selected answer summary inside Agent Activity" },
    StudioOption { value: "qa_card", label: "Structured Q&A Receipt", hint: "Framed surface receipt displaying question, selected options, and custom user input inside Agent Activity" },
    StudioOption { value: "hidden", label: "Hidden", hint: "Omit answered clarification & plan-approval trace entries from Agent Activity" },
];

pub(crate) const OPT_CHATCN_MATH_VARIANT: &[StudioOption] = &[
    StudioOption { value: "clean_block", label: "Clean Block", hint: "Minimal ChatCN formula block with hover copy action (Default)" },
    StudioOption { value: "aui_math_block", label: "Assistant-UI Math Block", hint: "Assistant-UI elements/math-block framed equation card with LaTeX/Source toggle & one-click copy" },
    StudioOption { value: "card_framed", label: "Framed Formula Card", hint: "Structured card container with subtle `LaTeX` header pill" },
    StudioOption { value: "accent_rail", label: "Accent Left Rail", hint: "Editorial formula block with 2px global-accent vertical bar" },
    StudioOption { value: "centered_paper", label: "Editorial Display", hint: "Generously padded centered mathematical showcase panel" },
];

pub(crate) const OPT_CHATCN_MERMAID_VARIANT: &[StudioOption] = &[
    StudioOption { value: "card_toolbar", label: "Card + Toolbar", hint: "Structured diagram card with zoom & source toggle bar (Default)" },
    StudioOption { value: "clean_canvas", label: "Frameless Canvas", hint: "Borderless transparent diagram canvas blending into prose" },
    StudioOption { value: "blueprint_grid", label: "Blueprint Grid", hint: "Fine drafting dot-grid backdrop framing architectural diagrams" },
    StudioOption { value: "compact_frame", label: "Compact Frame", hint: "Tight low-padding diagram panel for dense engineering threads" },
];

pub(crate) const OPT_CHATCN_JSON_VIEWER_VARIANT: &[StudioOption] = &[
    StudioOption { value: "tree_card", label: "Structured Tree Card", hint: "Collapsible searchable JSON tree inside a clean card (Default)" },
    StudioOption { value: "compact_mono", label: "Compact Dense Mono", hint: "Tight developer tree maximizing visible keys per screen" },
    StudioOption { value: "accent_gutter", label: "Accent Guide Rail", hint: "Structured tree with crisp global-accent left rail & key highlights" },
    StudioOption { value: "borderless_tree", label: "Borderless Inline Tree", hint: "Quiet frameless JSON inspector flowing directly inside markdown" },
];

pub(crate) const OPT_CHATCN_ANSI_OUTPUT_VARIANT: &[StudioOption] = &[
    StudioOption { value: "terminal_card", label: "Terminal Card", hint: "Standard ANSI terminal card with exit badge & duration (Default)" },
    StudioOption { value: "minimal_console", label: "Minimal Console", hint: "Quiet low-chrome monospace output strip with subtle hairline" },
    StudioOption { value: "accent_header", label: "Accent Top Edge", hint: "Terminal frame highlighted with a subtle global-accent top hairline" },
    StudioOption { value: "framed_log", label: "Inset Log Frame", hint: "Deep recessed console container with higher contrast edges" },
];

pub(crate) const OPT_CHATCN_SUBAGENT_VARIANT: &[StudioOption] = &[
    StudioOption { value: "drawer_worker_clean", label: "Clean Icon Rows (No Lines)", hint: "Lineless borderless worker rows with role icon, live timer & soft hover tint" },
    StudioOption { value: "drawer_worker_mono", label: "Compact Mono (No Lines)", hint: "Ultra-slim lineless monospace worker stack with live elapsed timer & icon controls" },
    StudioOption { value: "drawer_worker_rows", label: "Hairline Icon Rows", hint: "Single-line worker rows with subtle horizontal hairline dividers & Inspect/Stop icon buttons" },
    StudioOption { value: "drawer_progress_bars", label: "Hairline Progress", hint: "Icon worker rows paired with subtle active hairline bar & token telemetry" },
    StudioOption { value: "drawer_timeline_rail", label: "Accent Rail (No Lines)", hint: "Quiet left theme-accent rail framing lineless icon worker rows inside the drawer" },
    StudioOption { value: "drawer_compact_pills", label: "Compact Icon Pills", hint: "Tactile rounded worker pills minimizing vertical drawer height" },
];

pub(crate) const OPT_CHATCN_HANDOFF_VARIANT: &[StudioOption] = &[
    StudioOption { value: "card_banner", label: "Structured Banner", hint: "Full handoff card showing From → To, reason & context (Default)" },
    StudioOption { value: "arrow_pill", label: "Compact Transfer Pill", hint: "Sleek inline `Orchestrator → Specialist` capsule" },
    StudioOption { value: "timeline_step", label: "Accent Rail Step", hint: "Left-accented delegation step matching vertical execution rail" },
    StudioOption { value: "minimal_inline", label: "Minimal Inline Rule", hint: "Quiet editorial hairline rule announcing the specialist handoff" },
];

pub(crate) const OPT_COMPOSER_MENU_ANIMATION: &[StudioOption] = &[
    StudioOption { value: "transitions_dropdown", label: "Transitions.dev Dropdown", hint: "Origin-aware directional glide + scale growing smoothly from the trigger (Default)" },
    StudioOption { value: "spring_pop", label: "Spring Pop", hint: "Energetic physical spring pop-in rising with tactile overshoot" },
    StudioOption { value: "blur_rise", label: "Cross-Blur Rise", hint: "Optical 8px cross-blur dissolving smoothly while sliding into view" },
    StudioOption { value: "gooey_morph", label: "Gooey Morph", hint: "Elastic liquid stretch & blur morph unfolding out of the trigger" },
    StudioOption { value: "slide_glide", label: "Directional Slide", hint: "Crisp 14px directional slide glide with zero scale distortion" },
    StudioOption { value: "unfold_clip", label: "Clip-Path Unfold", hint: "Architectural curtain unfold revealing menu rows cleanly from the trigger edge" },
    StudioOption { value: "instant", label: "Instant (No Motion)", hint: "Zero transition delay for immediate keyboard workflows" },
];

pub(crate) const OPT_COMPOSER_MENU_DENSITY: &[StudioOption] = &[
    StudioOption { value: "compact", label: "Compact", hint: "Dense rows fitting more models, commands & context options at once" },
    StudioOption { value: "comfortable", label: "Comfortable", hint: "Generous vertical padding and breathing room per menu row" },
];

pub(crate) const OPT_CHATCN_MESSAGE_LAYOUT: &[StudioOption] = &[
    StudioOption { value: "auto", label: "Auto (Bubble + Flat)", hint: "Subtle right-aligned user bubble with flat document-style assistant replies (Default)" },
    StudioOption { value: "flat", label: "Flat Stream", hint: "Full-width left-aligned editorial turns for both user and assistant" },
    StudioOption { value: "compact", label: "Compact Log", hint: "Tighter 14px density for fast-scanning agent transcripts" },
    StudioOption { value: "beui_message", label: "BeUI Message", hint: "BeUI spring-entering Message layout with soft surface bubbles" },
    StudioOption { value: "beui_bubble", label: "BeUI Message Bubble", hint: "BeUI tinted MessageBubble framing user turns cleanly" },
];

pub(crate) const OPT_CHATCN_MARKDOWN_DENSITY: &[StudioOption] = &[
    StudioOption { value: "default", label: "Default (15/24)", hint: "Crisp ChatCN editorial body scale (Default)" },
    StudioOption { value: "comfortable", label: "Comfortable (16/26)", hint: "Slightly larger, airier reading scale for long answers" },
];

pub(crate) const OPT_CHATCN_EMPTY_ALIGN: &[StudioOption] = &[
    StudioOption { value: "center", label: "Centered", hint: "Optically centered greeting, composer & starter prompts (Default)" },
    StudioOption { value: "top", label: "Top Aligned", hint: "Left-aligned greeting near the top with bottom-docked composer" },
];

pub(crate) const OPT_CHATCN_SUGGESTIONS_VARIANT: &[StudioOption] = &[
    StudioOption { value: "chips", label: "Chips", hint: "Compact rounded starter pills (Default)" },
    StudioOption { value: "rows", label: "Rows", hint: "Clean full-width hairline prompt rows with trailing arrow" },
    StudioOption { value: "cards", label: "Cards", hint: "2-column starter cards with icon & title" },
    StudioOption { value: "ai_elements_suggestions", label: "AI Elements Suggestions", hint: "shadcn/ui AI Elements rounded capsule prompt suggestion strip" },
];

pub(crate) const OPT_AGENT_MESSAGE_LAYOUT: &[StudioOption] = &[
    StudioOption { value: "flat", label: "Flat Editorial (Default)", hint: "Clean borderless full-width document prose for assistant answers" },
    StudioOption { value: "subtle_surface", label: "Subtle Surface", hint: "Soft quiet surface backdrop framing assistant responses" },
    StudioOption { value: "hairline_card", label: "Hairline Card", hint: "Crisp 1px bordered card container around assistant replies" },
    StudioOption { value: "accent_rail", label: "Accent Left Rail", hint: "Clean 2px theme-accent left edge rail guiding long replies" },
    StudioOption { value: "beui_message", label: "BeUI Message", hint: "BeUI spring-entering assistant message surface" },
    StudioOption { value: "beui_bubble", label: "BeUI Message Bubble", hint: "BeUI softly framed bubble around assistant turns" },
];

pub(crate) const OPT_CONTEXT_METER_MENU_STYLE: &[StudioOption] = &[
    StudioOption { value: "detailed_breakdown", label: "Detailed Breakdown (Default)", hint: "ChatCN stacked progress bar, model badge & per-tier token rows" },
    StudioOption { value: "compact_bars", label: "Compact Tier Bars", hint: "Tight horizontal mini-bars per tier with tabular percentages" },
    StudioOption { value: "minimal_summary", label: "Minimal Readout", hint: "Quiet numeric used / remaining summary without extra clutter" },
    StudioOption { value: "kokonut_dithered", label: "KokonutUI Bayer Dither", hint: "KokonutUI 4×4 Bayer-dithered segmented bar with auto-compact threshold & hover breakdown" },
    StudioOption { value: "aui_breakdown", label: "Assistant-UI Context Display", hint: "Assistant-UI elements/context-display progress header & structured tier rows" },
    StudioOption { value: "ai_elements_panel", label: "AI Elements Context Panel", hint: "shadcn/ui AI Elements compact percentage header, thin bar & token list" },
    StudioOption { value: "beui_segmented", label: "BeUI Segmented Breakdown", hint: "BeUI multi-segment progress bar with System / Memory / Tools / History / Free rows" },
    StudioOption { value: "reactbits_context_meter", label: "React Bits ContextMeter", hint: "React Bits Micro instrument breakdown panel with graduated tick ruler, segmented occupancy rail & pressure telemetry" },
    StudioOption { value: "orbui_context_meter", label: "OrbUI Context Meter", hint: "OrbUI spring-animated SVG ring card with rolling AnimatedNumber percentage & compact token telemetry" },
];

pub(crate) const OPT_COMPOSER_LOADER_STYLE: &[StudioOption] = &[
    StudioOption { value: "none", label: "Off / Clean (Default)", hint: "Keep the composer rim static while the agent works" },
    StudioOption { value: "boardui_composer_loader", label: "BoardUI Composer Loader", hint: "Iridescent SVG light band & inward bloom orbiting the composer rim while working" },
    StudioOption { value: "libraries_border_beam", label: "Libraries.dev Border Beam", hint: "Luminous BorderBeam light runner traveling along the prompt input border" },
    StudioOption { value: "conic_sweep", label: "Conic Prism Sweep", hint: "Smooth continuous 360° conic-gradient rim border gliding around the composer" },
    StudioOption { value: "dual_comet", label: "Dual Orbital Comets", hint: "Two opposing luminous comets chasing symmetrically around the prompt perimeter" },
    StudioOption { value: "pulse_halo", label: "Breathing Rim Halo", hint: "Soft ambient edge corona breathing calmly while Zenko thinks and runs tools" },
    StudioOption { value: "dashed_marching", label: "Precision Marching Dashes", hint: "Crisp architectural SVG marching dashes tracing the composer edge" },
    StudioOption { value: "shimmer_top_bar", label: "Top Rim Laser Bar", hint: "Sleek kinetic scanning light bar sweeping along the top composer rim" },
];

pub(crate) const OPT_COMPOSER_LOADER_COLOR_TONE: &[StudioOption] = &[
    StudioOption { value: "theme_accent", label: "Theme Accent (Default)", hint: "Strictly inherits your active 60/30/10 global theme accent color" },
    StudioOption { value: "iridescent", label: "Iridescent Prism", hint: "BoardUI signature teal -> sky -> magenta -> mint refraction spectrum" },
    StudioOption { value: "vermilion_ember", label: "Vermilion Ember", hint: "Obsidian Vermilion warm amber-to-crimson luminous trail" },
    StudioOption { value: "ocean", label: "Ocean Cyan", hint: "Cool cyan, cobalt, and deep indigo refractive spectrum" },
    StudioOption { value: "sunset", label: "Sunset Coral", hint: "Golden amber, coral orange, and rose perimeter glow" },
    StudioOption { value: "emerald", label: "Emerald Pulse", hint: "Crisp emerald, mint, and teal status energy" },
    StudioOption { value: "mono", label: "Neutral Silver", hint: "Minimal monochrome foreground shimmer for distraction-free focus" },
    StudioOption { value: "custom", label: "Custom Colors", hint: "Pick your own primary and secondary hex colors for the active rim loader" },
];

pub(crate) const OPT_SEND_BUTTON_EFFECT: &[StudioOption] = &[
    StudioOption { value: "default", label: "Default Clean", hint: "Standard theme-matched Send / Stop button (Default)" },
    StudioOption { value: "libraries_metal_fx", label: "Libraries.dev MetalFx", hint: "Liquid-metal wandering halo & cursor-tilt specular ring around Send button" },
];

pub(crate) const OPT_INLINE_CHIP_STYLE: &[StudioOption] = &[
    StudioOption { value: "chatcn", label: "ChatCN Inline Chip", hint: "Quiet ChatCN context tag with icon and subtle dismiss button (Default)" },
    StudioOption { value: "boardui_chip", label: "BoardUI Chip", hint: "BoardUI tactile precision capsule with crisp inner highlight and press spring" },
];

pub(crate) const OPT_PROFILE_MENU_STYLE: &[StudioOption] = &[
    StudioOption { value: "motion_brew_profile", label: "Motion Brew Profile Menu", hint: "Staggered workspace card with gliding hover pill, animated line icons & Light/Dark/System appearance switch (Default)" },
    StudioOption { value: "compact_card", label: "Compact Workspace Card", hint: "Tight profile summary card with essential quick links" },
    StudioOption { value: "minimal_row", label: "Minimal Account Row", hint: "Single horizontal user strip anchored quietly at the sidebar footer" },
];

pub(crate) const OPT_CHATCN_COMPOSER_VARIANT: &[StudioOption] = &[
    StudioOption { value: "default", label: "Default", hint: "Clean ChatCN composer with textarea above toolbar (Default)" },
    StudioOption { value: "floating", label: "Floating", hint: "Subtle translucent surface with soft backdrop blur" },
    StudioOption { value: "minimal", label: "Minimal Single-Row", hint: "Compact one-line pill composer with inline submit button" },
    StudioOption { value: "hero", label: "Hero", hint: "Generous 18px input area with larger padding" },
    StudioOption { value: "beui_prompt_input", label: "BeUI Prompt Input", hint: "BeUI sculpted elevated prompt input shell with tactile focus accent" },
    StudioOption { value: "uistacks_docked", label: "UIStacks Docked Composer", hint: "UIStacks bottom-docked hairline bar with inline toolbar & clean divider" },
    StudioOption { value: "tweenly_ai_input", label: "Tweenly AI Input", hint: "Sculpted rounded-3xl floating AI input with recessed inner focus halo" },
    StudioOption { value: "easyui_prompt_input", label: "EasyUI Prompt Input", hint: "Crisp architectural command frame with subtle accent focus ring & toolbar rail" },
    StudioOption { value: "motion_brew_prompt", label: "Motion Brew Prompt", hint: "Motion Brew shimmer-edge composer with smooth focus elevation" },
    StudioOption { value: "beui_pro_input", label: "BeUI Pro Input", hint: "BeUI Pro command-deck prompt input with elevated hairline frame" },
    StudioOption { value: "fabrickit_textarea", label: "FabricKit Minimal + More Menu", hint: "Minimal composer strip with inline Attach, Model, Context, Voice & Send beside a customizable 3-dot More Menu for Permission Mode & ZMode" },
    StudioOption { value: "breeze_glow_prompt", label: "Breeze Glow Prompt", hint: "@breeze/glow-prompt luminous theme-accent glow halo composer with soft breathing focus aura" },
    StudioOption { value: "mvpblocks_v0_chat", label: "MVPBlocks v0 Chat", hint: "MVPBlocks v0-style centered elevated composer with generous textarea, recessed action rail & crisp bordered submit button" },
];

pub(crate) const OPT_CHATCN_SEND_ICON: &[StudioOption] = &[
    StudioOption { value: "arrow_up", label: "Arrow Up", hint: "Crisp upward arrow submit glyph (Default)" },
    StudioOption { value: "send_plane", label: "Paper Plane", hint: "Classic message paper-plane send icon" },
    StudioOption { value: "corner_return", label: "Enter Return", hint: "Technical keyboard return arrow icon" },
    StudioOption { value: "chevron_up", label: "Chevron Up", hint: "Minimal upward chevron glyph" },
    StudioOption { value: "sparkles", label: "Sparkle Dispatch", hint: "Expressive AI sparkle submit icon" },
    StudioOption { value: "bolt", label: "Quick Bolt", hint: "High-speed lightning dispatch glyph" },
    StudioOption { value: "rocket", label: "Icon · Launch Rocket", hint: "Themed rocket launch submit icon" },
    StudioOption { value: "wand", label: "Icon · Magic Wand", hint: "Themed magic wand dispatch icon" },
    StudioOption { value: "ascii_arrow", label: "ASCII · ↑", hint: "Crisp monospace ASCII upward arrow ↑" },
    StudioOption { value: "ascii_go", label: "ASCII · >>", hint: "Fast-forward monospace ASCII chevron >>" },
    StudioOption { value: "ascii_return", label: "ASCII · ↵", hint: "Classic monospace ASCII carriage return glyph ↵" },
    StudioOption { value: "ascii_exec", label: "ASCII · >_", hint: "Terminal prompt dispatch glyph >_" },
    StudioOption { value: "kaomoji_send", label: "Kaomoji · (ﾉ´ヮ`)ﾉ", hint: "Playful launch kaomoji send button (ﾉ´ヮ`)ﾉ" },
    StudioOption { value: "kaomoji_go", label: "Kaomoji · (•̀ᴗ•́)و", hint: "Focused determined kaomoji send button (•̀ᴗ•́)و" },
    StudioOption { value: "kaomoji_star", label: "Kaomoji · (★‿★)", hint: "Bright sparkle-eye kaomoji send button (★‿★)" },
];

pub(crate) const OPT_CHATCN_CONTEXT_METER: &[StudioOption] = &[
    StudioOption { value: "ring", label: "Pie Ring", hint: "16px pie-sector ring gauge + percentage with breakdown popover (Default)" },
    StudioOption { value: "bar", label: "Progress Bar", hint: "Compact horizontal bar + token ratio readout with breakdown popover" },
    StudioOption { value: "aui_context_display", label: "Assistant-UI Context Display", hint: "Assistant-UI elements/context-display gauge trigger with segmented breakdown popover" },
    StudioOption { value: "smoothui_meter", label: "SmoothUI AI Context Meter", hint: "SmoothUI spring threshold SVG ring with compact token ratio & hover breakdown" },
    StudioOption { value: "kokonut_meter", label: "KokonutUI AI Context Meter", hint: "KokonutUI 4×4 Bayer-dithered ring & segmented context capacity meter" },
    StudioOption { value: "uistacks_meter", label: "UIStacks Context Meter", hint: "UIStacks segmented capacity pill with tabular headroom & hover breakdown" },
    StudioOption { value: "ai_elements_context", label: "AI Elements Context", hint: "shadcn/ui AI Elements SVG ring trigger with progress bar & token breakdown popover" },
    StudioOption { value: "beui_meter", label: "BeUI Context Meter", hint: "BeUI animated numeric context meter with segmented token breakdown tooltip" },
    StudioOption { value: "beui_pro_context_meter", label: "BeUI Pro Context Meter", hint: "BeUI Pro compact token-pressure ring pill" },
    StudioOption { value: "uiarc_usage_meter", label: "UIArc Usage Meter", hint: "UIArc segmented arc telemetry meter with crisp tabular percentage" },
    StudioOption { value: "reactbits_context_meter", label: "React Bits ContextMeter", hint: "React Bits Micro precision instrument pill with graduated tick-bar, circular arc & tabular occupancy readout" },
    StudioOption { value: "orbui_context_meter", label: "OrbUI Context Meter", hint: "OrbUI spring-animated SVG context ring with rolling AnimatedNumber percentage & warning/danger thresholds" },
];

pub(crate) const OPT_APPROVAL_STYLE_CHATCN: &[StudioOption] = &[
    StudioOption { value: "drawer_minimal", label: "Minimal Icon Bar", hint: "Single-row tool icon, command preview & rounded Deny / Always / Allow icon pills (Default)" },
    StudioOption { value: "drawer_scope_clean", label: "Clean Args + Icons (No Lines)", hint: "Tool icon with lineless key-value argument rows & minimal icon pills" },
    StudioOption { value: "drawer_scope_audit", label: "Hairline Args + Icons", hint: "Tool icon with hairline-divided argument rows & minimal icon pills" },
    StudioOption { value: "drawer_hold_confirm", label: "Hold Guard + Trust Pill", hint: "Tactile hold-to-allow pill for destructive tools & one-click Trust toggle pill" },
    StudioOption { value: "drawer_keycap_bar", label: "Icon Keycaps (Y/A/N)", hint: "Icon pills with Y / A / N keycap hints & collapsible raw args disclosure" },
    StudioOption { value: "drawer_compact_mono", label: "Compact Mono Strip", hint: "Ultra-slim terminal icon strip with compact icon triggers" },
];

pub(crate) const OPT_SOURCES_DRAWER_STYLE: &[StudioOption] = &[
    StudioOption { value: "chatcn_source_document", label: "ChatCN Sources Drawer", hint: "Collapsible site-favicon sources drawer beneath grounded replies (Default)" },
    StudioOption { value: "beui_kit_citations", label: "BeUI Sources Drawer", hint: "BeUI collapsible numbered source list with website favicons" },
    StudioOption { value: "ai_elements_sources", label: "AI Elements Sources", hint: "shadcn/ui AI Elements 'Used N sources' favicon stack & link list" },
    StudioOption { value: "uistacks_citation_row", label: "UIStacks Sources Row", hint: "UIStacks stacked website-favicon pill expanding into source cards" },
    StudioOption { value: "smoothui_sources", label: "SmoothUI Sources", hint: "SmoothUI favicon-stacked expandable sources trigger with smooth card grid" },
    StudioOption { value: "kokonut_citations", label: "KokonutUI Sources", hint: "KokonutUI stacked website favicons & animated expandable source list" },
];

pub(crate) const OPT_INLINE_CITATIONS_STYLE: &[StudioOption] = &[
    StudioOption { value: "aicss_inline_citations", label: "AICSS Inline Citations", hint: "aicss.dev interactive numbered citation chips with website favicons & preview card (Default)" },
    StudioOption { value: "uistacks_citation", label: "UIStacks Inline Citation", hint: "UIStacks clickable inline superscript citation badges with preview cards" },
    StudioOption { value: "kokonut_citations", label: "KokonutUI Inline Citations", hint: "KokonutUI hover-preview inline citations with site favicons" },
    StudioOption { value: "beui_inline_badge", label: "BeUI Citation Badges", hint: "BeUI compact rounded numbered citation chips" },
    StudioOption { value: "minimal_pills", label: "Minimal Domain Pills", hint: "Quiet favicon + domain hairline pills" },
];

pub(crate) const OPT_COMPOSER_CURSOR_STYLE: &[StudioOption] = &[
    StudioOption { value: "skiper106_smooth", label: "Skiper106 Smooth Caret", hint: "Physics-sprung smooth gliding accent vertical caret (Default)" },
    StudioOption { value: "block_glide", label: "Terminal Block Glide", hint: "Translucent accent block cursor gliding smoothly with spring physics" },
    StudioOption { value: "underline_glide", label: "Underline Glide", hint: "Architectural bottom underline caret gliding smoothly across characters" },
    StudioOption { value: "beam_pulse", label: "Beam Pulse Caret", hint: "Smooth gliding caret with calm breathing vertical pulse" },
    StudioOption { value: "native", label: "Native System Caret", hint: "Standard browser caret tinted with your global theme accent" },
];

pub(crate) const OPT_COMPOSER_CURSOR_SPEED: &[StudioOption] = &[
    StudioOption { value: "snappy", label: "Snappy", hint: "Tight high-stiffness spring tracking rapid typing" },
    StudioOption { value: "smooth", label: "Smooth (Skiper106)", hint: "Balanced Skiper106 spring glide (stiffness 500, damping 30) (Default)" },
    StudioOption { value: "elastic", label: "Elastic", hint: "Playful expressive glide with gentle settle" },
];

pub(crate) const OPT_COMPOSER_INPUT_ANIMATION: &[StudioOption] = &[
    StudioOption { value: "skiper106_focus", label: "Skiper106 Focus Ring", hint: "Crisp theme-accent focus outline wrapping the full composer shell (Default)" },
    StudioOption { value: "keystroke_bloom", label: "Keystroke Accent Bloom", hint: "Subtle bottom accent pulse sweeping on each keystroke" },
    StudioOption { value: "placeholder_slide", label: "Placeholder Glide", hint: "Placeholder copy gently glides forward on focus" },
    StudioOption { value: "none", label: "Clean Instant", hint: "No focus or keystroke motion animation" },
];

pub(crate) const OPT_COMPOSER_FOCUS_STYLE: &[StudioOption] = &[
    StudioOption { value: "accent_border", label: "Crisp Focus Border", hint: "Clean colored border lighting up cleanly around the full chat input box on focus (Default)" },
    StudioOption { value: "glow_halo", label: "Soft Glow Halo", hint: "Colored focus border paired with a soft diffused outer halo" },
    StudioOption { value: "breathe_ring", label: "Breathing Focus Ring", hint: "Calm continuous breathing corona pulsing gently along the focused composer border" },
    StudioOption { value: "lift_elevate", label: "Elevation Lift", hint: "Tactile upward lift with colored focus edge and deeper floating elevation shadow" },
    StudioOption { value: "sweep_border", label: "Focus Sweep Pulse", hint: "Kinetic luminous highlight ripple expanding & settling around the composer on focus" },
    StudioOption { value: "conic_orbit", label: "Orbiting Focus Beam", hint: "Continuous luminous conic beam gliding smoothly along the focused composer rim" },
    StudioOption { value: "top_accent_bar", label: "Top Accent Line", hint: "Center-expanding glowing accent hairline gliding across the top composer edge" },
    StudioOption { value: "corner_brackets", label: "Precision Corner Brackets", hint: "Architectural glowing accent corner ticks illuminating all 4 corners on focus" },
    StudioOption { value: "boardui_composer_loader", label: "BoardUI Composer Rim", hint: "Iridescent SVG light band & inward bloom orbiting the focused composer rim" },
    StudioOption { value: "libraries_border_beam", label: "Libraries.dev Border Beam", hint: "Luminous BorderBeam light runner traveling along the focused prompt input border" },
    StudioOption { value: "conic_sweep", label: "Conic Prism Sweep", hint: "Smooth continuous 360° conic-gradient rim border gliding around the focused composer" },
    StudioOption { value: "dual_comet", label: "Dual Orbital Comets", hint: "Two opposing luminous comets chasing symmetrically around the focused prompt perimeter" },
    StudioOption { value: "pulse_halo", label: "Breathing Rim Halo", hint: "Soft ambient edge corona breathing calmly around the focused composer" },
    StudioOption { value: "dashed_marching", label: "Precision Marching Dashes", hint: "Crisp architectural SVG marching dashes tracing the focused composer edge" },
    StudioOption { value: "shimmer_top_bar", label: "Top Rim Laser Bar", hint: "Sleek kinetic scanning light bar sweeping along the top focused composer rim" },
    StudioOption { value: "none", label: "None (Static)", hint: "Keep the chat input box border static when focused" },
];

pub(crate) const OPT_COMPOSER_FOCUS_INTENSITY: &[StudioOption] = &[
    StudioOption { value: "subtle", label: "Subtle", hint: "Quiet refined focus highlight with restrained halo" },
    StudioOption { value: "balanced", label: "Balanced (Default)", hint: "Crisp legible focus edge and balanced ambient glow" },
    StudioOption { value: "vivid", label: "Vivid", hint: "High-visibility luminous focus ring & stronger glow spread" },
];

pub(crate) const OPT_COMPOSER_FOCUS_COLOR: &[StudioOption] = &[
    StudioOption { value: "theme_accent", label: "Theme Accent", hint: "Inherit the active theme's primary accent color (Default)" },
    StudioOption { value: "border_strong", label: "Strong Neutral", hint: "Crisp neutral strong theme border without accent tint" },
    StudioOption { value: "foreground", label: "High-Contrast Ink", hint: "High-contrast theme foreground ink edge on focus" },
    StudioOption { value: "iridescent", label: "Iridescent Prism", hint: "BoardUI signature teal -> sky -> magenta -> mint refraction spectrum" },
    StudioOption { value: "vermilion_ember", label: "Vermilion Ember", hint: "Obsidian Vermilion warm amber-to-crimson luminous trail" },
    StudioOption { value: "ocean", label: "Ocean Cyan", hint: "Cool cyan, cobalt, and deep indigo refractive spectrum" },
    StudioOption { value: "sunset", label: "Sunset Coral", hint: "Golden amber, coral orange, and rose perimeter glow" },
    StudioOption { value: "emerald", label: "Emerald Pulse", hint: "Crisp emerald, mint, and teal focus spectrum" },
    StudioOption { value: "mono", label: "Neutral Silver", hint: "Minimal monochrome foreground shimmer for distraction-free focus" },
    StudioOption { value: "custom", label: "Custom Colors", hint: "Pick custom primary and secondary hex colors for the focused chat input border" },
];

pub(crate) const OPT_COMPOSER_BACKDROP_STYLE: &[StudioOption] = &[
    StudioOption { value: "soft_blur_shadow", label: "Soft Blur + Shadow", hint: "Feathered top & bottom rim blur with soft floating elevation shadow and zero surrounding box (Default)" },
    StudioOption { value: "deep_frosted_veil", label: "Deep Frosted Blur", hint: "Stronger feathered frosted top & bottom rim blur with deeper grounding elevation shadow" },
    StudioOption { value: "top_bottom_vignette", label: "Top & Bottom Vignette", hint: "Gentle feathered theme-canvas vignette fade strictly at top & bottom composer rims" },
    StudioOption { value: "crisp_shadow", label: "Shadow Only", hint: "Crystal-clear transparent surroundings with crisp top & bottom floating shadow only" },
    StudioOption { value: "none", label: "None (Clean Float)", hint: "Zero blur or elevation shadow around the floating chat input" },
];

pub(crate) const OPT_SOURCES_STYLE_CHATCN: &[StudioOption] = &[
    StudioOption { value: "chatcn_source_document", label: "ChatCN Sources Drawer", hint: "Collapsible citation drawer beneath grounded replies (Default)" },
    StudioOption { value: "aicss_inline_citations", label: "AICSS Inline Citations", hint: "aicss.dev interactive numbered citation chips with expandable source preview card" },
    StudioOption { value: "smoothui_sources", label: "SmoothUI AI Sources", hint: "SmoothUI pill-stacked expandable citations with smooth card reveal" },
    StudioOption { value: "kokonut_citations", label: "KokonutUI AI Sources", hint: "KokonutUI stacked site monograms & animated expandable citations list" },
    StudioOption { value: "uistacks_citation_row", label: "UIStacks Citation Row", hint: "UIStacks stacked favicon row expanding into linked source cards" },
    StudioOption { value: "uistacks_citation", label: "UIStacks Inline Citation", hint: "UIStacks clickable inline superscript citation badges with preview cards" },
    StudioOption { value: "ai_elements_sources", label: "AI Elements Sources", hint: "shadcn/ui AI Elements 'Used N sources' collapsible link list" },
    StudioOption { value: "beui_kit_citations", label: "BeUI Citations", hint: "BeUI favicon stack & expandable numbered source list" },
];

pub(crate) const OPT_CODE_BLOCK_STYLE_CHATCN: &[StudioOption] = &[
    StudioOption { value: "chatcn_code_block", label: "ChatCN Code Block", hint: "Syntax-highlighted multi-line code card with copy & wrap controls (Default)" },
    StudioOption { value: "rareui_code_block", label: "RareUI Code Block", hint: "RareUI accent-tinted Prism code block with spring checkmark copy" },
    StudioOption { value: "shadcn_code_block", label: "shadcn Code Block", hint: "Clean New-York shadcn code card with language badge, line numbers & wrap toggle" },
    StudioOption { value: "beui_code_block", label: "BeUI Code Block", hint: "BeUI animated streaming code block with rolling copy feedback" },
    StudioOption { value: "kobra_code_block", label: "Kobra Code Block", hint: "Kobra editorial dark-room code card with filename tab & copy indicator" },
    StudioOption { value: "easeui_code_block", label: "EaseUI Code Block", hint: "EaseUI minimalist hairline code card with smooth copy badge" },
];

pub(crate) const OPT_DIFF_STYLE_CHATCN: &[StudioOption] = &[
    StudioOption { value: "chatcn_diff", label: "ChatCN File Edit Diff", hint: "Inline +add/-del header with expandable unified diff (Default)" },
    StudioOption { value: "aui_code_diff", label: "Assistant-UI Code Diff", hint: "Assistant-UI elements/code-diff unified/split line-numbered patch viewer" },
    StudioOption { value: "aui_reviewable_diff", label: "Assistant-UI Reviewable Diff", hint: "Assistant-UI elements/reviewable-diff with per-hunk Accept/Reject review actions" },
    StudioOption { value: "kokonut_diff", label: "KokonutUI AI Diff Review", hint: "KokonutUI multi-file reviewable diff with 5-block bar, Accept/Reject & Undo" },
    StudioOption { value: "beui_file_diff", label: "BeUI File Diff", hint: "BeUI structured line-numbered diff card with semantic addition/removal rails" },
    StudioOption { value: "beui_pro_diff", label: "BeUI Pro Diff Review", hint: "BeUI Pro multi-file diff summary with change counters & collapsible patches" },
];

pub(crate) const OPT_SCROLL_TO_BOTTOM_STYLE: &[StudioOption] = &[
    StudioOption { value: "floating_circle", label: "Floating Circle", hint: "Clean circular floating jump-to-latest button (Default)" },
    StudioOption { value: "pill_label", label: "Pill with Label", hint: "Compact rounded capsule displaying icon + 'Jump to latest' label" },
    StudioOption { value: "minimal_glass", label: "Frosted Glass", hint: "Translucent blurred glass floating jump button" },
    StudioOption { value: "accent_ring", label: "Accent Ring", hint: "Subtle theme-accent ring highlight around the jump button" },
    StudioOption { value: "compact_square", label: "Compact Square", hint: "Architectural softly-rounded square jump button" },
    StudioOption { value: "shadow_drop", label: "Elevated Drop", hint: "Crisp sculpted floating button with deeper elevation shadow" },
];

pub(crate) const OPT_SCROLL_TO_BOTTOM_ICON: &[StudioOption] = &[
    StudioOption { value: "arrow_down", label: "Arrow Down", hint: "Clean downward arrow glyph (Default)" },
    StudioOption { value: "chevron_down", label: "Chevron Down", hint: "Minimal single chevron down icon" },
    StudioOption { value: "chevrons_down", label: "Double Chevron", hint: "Expressive double-chevron fast-jump icon" },
    StudioOption { value: "corner_down", label: "Corner Return", hint: "Directional jump-to-bottom corner arrow" },
    StudioOption { value: "move_down", label: "Long Arrow", hint: "Slender elongated downward pointer" },
];

pub(crate) const OPT_SCROLL_TO_BOTTOM_POSITION: &[StudioOption] = &[
    StudioOption { value: "center", label: "Center", hint: "Centered directly above the composer (Default)" },
    StudioOption { value: "left", label: "Left Side", hint: "Anchored cleanly along the left edge of the chat column" },
    StudioOption { value: "right", label: "Right Side", hint: "Anchored cleanly along the right edge of the chat column" },
];

pub(crate) const OPT_STREAMING_STYLE_CHATCN: &[StudioOption] = &[
    StudioOption { value: "chatcn_streaming_text", label: "ChatCN Streaming Text", hint: "Cadence-smoothed streaming text reveal (Default)" },
    StudioOption { value: "breeze_blur_reveal", label: "Breeze Blur Reveal", hint: "@breeze/blur-reveal upward optical blur-to-sharp token glide" },
    StudioOption { value: "aicss_streaming_text", label: "AICSS Streaming Text", hint: "aicss.dev pure-CSS optical blur-fade word stream with accent pulse cursor" },
    StudioOption { value: "aui_streaming_text", label: "Assistant-UI Streaming Text", hint: "Assistant-UI elements/streaming-text smooth token cadence stream" },
    StudioOption { value: "transitions_stream", label: "Transitions.dev Streaming Text", hint: "Transitions.dev optical cross-blur word reveal condensing cleanly into focus" },
    StudioOption { value: "smoothui_response", label: "SmoothUI AI Response", hint: "SmoothUI fluid blur-settling response stream with crisp copy action" },
    StudioOption { value: "rareui_streaming", label: "RareUI Streaming Response", hint: "RareUI word-by-word sharpen stream with gliding dot caret & spring actions" },
    StudioOption { value: "halaska_streaming_text", label: "Halaska StreamingText", hint: "Halaska crisp character-cadence streaming text with live accent cursor" },
    StudioOption { value: "beui_streaming", label: "BeUI Streaming Response", hint: "BeUI streaming response container with spring reveal and built-in actions" },
    StudioOption { value: "interior_stream", label: "Interior Streaming Text", hint: "Interior crisp editorial word-reveal text stream" },
    StudioOption { value: "kobra_stream", label: "Kobra Streaming Text", hint: "Kobra smooth progressive token-fade stream" },
    StudioOption { value: "easeui_stream", label: "EaseUI Streaming Response", hint: "EaseUI unstyled clean streaming container with completion fade-in actions" },
];

pub(crate) const OPT_TODO_STYLE_CHATCN: &[StudioOption] = &[
    StudioOption { value: "minimal_rings", label: "Minimal Rings", hint: "Calm monochrome ring spinner & dashed pending circles with uniform 1px border (Default)" },
    StudioOption { value: "minimal_accent_arc", label: "Accent Ring", hint: "Same calm minimal drawer with active theme-accent spinning arc & whisper left notch" },
    StudioOption { value: "minimal_numbered", label: "Numbered Steps", hint: "Clean tabular 01/02/03 mono step numbers with spinning active ring" },
    StudioOption { value: "minimal_checklist", label: "Minimal Checklist", hint: "Crisp hairline square checkboxes with clean check marks & spinning active ring" },
    StudioOption { value: "minimal_compact_mono", label: "Compact Mono", hint: "Ultra-slim monospace drawer rows with subtle › active caret" },
    StudioOption { value: "beui_todo", label: "BeUI Todo List", hint: "@beui/todo-list spring status dots, progress summary bar & crisp completed checkmarks inside the docked drawer" },
    StudioOption { value: "originui_checkbox", label: "OriginUI Checkbox", hint: "Radix Checkbox + strikethrough Label rows with crisp SVG checkmark & indeterminate state inside the drawer" },
    StudioOption { value: "aui_todo_list", label: "Assistant-UI Todo List", hint: "Assistant-UI elements/todo-list structured task rows with live status pill & counter inside the drawer" },
    StudioOption { value: "microkit_ring_check", label: "Microkit Progress Ring Check", hint: "@microkit/progress-ring-check animated SVG ring filling smoothly into a crisp drawn checkmark per row" },
    StudioOption { value: "kokonut_ai_todo", label: "KokonutUI AI Todo", hint: "@kokonutui/ai-todo compact animated progress strip with tactile check capsules & subtle row glide" },
];

pub(crate) const OPT_BADGE_STYLE: &[StudioOption] = &[
    StudioOption { value: "beui_animated_badge", label: "BeUI Animated Badge", hint: "BeUI rolling-icon semantic status badge (Default)" },
    StudioOption { value: "boardui_chip", label: "BoardUI Chip", hint: "BoardUI tactile precision capsule chip with crisp inner rim" },
    StudioOption { value: "libraries_metal_fx", label: "Libraries.dev MetalBadge", hint: "Liquid-metal specular halo badge with chromatic sheen" },
    StudioOption { value: "minimal_pill", label: "Minimal Pill", hint: "Quiet hairline monochrome capsule badge" },
    StudioOption { value: "accent_outline", label: "Accent Outline", hint: "Crisp theme-accent outlined badge" },
];

pub(crate) const OPT_CHECKBOX_STYLE: &[StudioOption] = &[
    StudioOption { value: "beui_checkbox", label: "BeUI Spring Checkbox", hint: "BeUI SVG stroke-draw animated checkbox (Default)" },
    StudioOption { value: "native_crisp", label: "Crisp Square", hint: "High-contrast architectural square checkbox" },
    StudioOption { value: "rounded_pill", label: "Soft Circle", hint: "Circular rounded check control" },
];

pub(crate) const OPT_CHATCN_COMPOSER_WIDTH: &[StudioOption] = &[
    StudioOption { value: "compact", label: "Compact (680px)", hint: "Focused prompt box aligned to narrow reading column" },
    StudioOption { value: "balanced", label: "Balanced (780px)", hint: "Classic Zenko composer width matching the conversation column (Default)" },
    StudioOption { value: "wide", label: "Wide (920px)", hint: "Roomier prompt box for long multi-line prompts" },
    StudioOption { value: "xl", label: "Extra Wide (1080px)", hint: "Expansive widescreen composer for broad displays" },
    StudioOption { value: "ultra", label: "Ultra Wide (1280px)", hint: "Maximum structured composer span for ultra-wide monitors" },
    StudioOption { value: "match_stream", label: "Match Chat Width", hint: "Automatically matches the configured Chat Column / Custom px Width" },
];

pub(crate) const OPT_CHATCN_BORDER_STYLE: &[StudioOption] = &[
    StudioOption { value: "default", label: "Default", hint: "ChatCN subtle shadow-ring border inheriting active theme tokens" },
    StudioOption { value: "none", label: "Borderless", hint: "Zero borders — pure surface elevation separation" },
    StudioOption { value: "ultra_thin", label: "Very Thin (0.5px)", hint: "Ultra-delicate 0.5px razor hairline border" },
    StudioOption { value: "hairline", label: "Hairline", hint: "Crisp 1px neutral border derived from your theme border token" },
    StudioOption { value: "crisp", label: "Strong Edge", hint: "Higher-contrast 1px border using border-strong" },
    StudioOption { value: "accent_tint", label: "Accent Tint", hint: "Subtle theme accent tinted edge across composer & cards" },
];

pub(crate) const OPT_CHATCN_CORNER_STYLE: &[StudioOption] = &[
    StudioOption { value: "inherit", label: "Inherit Theme", hint: "Follows your Global Foundation corner radius (Default)" },
    StudioOption { value: "sharp", label: "Sharp (2px–4px)", hint: "Crisp architectural corners across cards, composer & bubbles" },
    StudioOption { value: "subtle", label: "Subtle (6px–8px)", hint: "Restrained modern corner geometry" },
    StudioOption { value: "rounded", label: "Rounded (10px–14px)", hint: "Balanced rounded corners across chat primitives" },
    StudioOption { value: "soft", label: "Soft (16px–20px)", hint: "Generous pillowy corners on composer, bubbles & panels" },
    StudioOption { value: "pill", label: "Pill (22px–28px)", hint: "Sculpted capsule geometry for composer & user bubbles" },
];

pub(crate) const OPT_CHATCN_SURFACE_BG: &[StudioOption] = &[
    StudioOption { value: "default", label: "Default", hint: "Standard ChatCN neutral surfaces derived from your 60/30/10 theme" },
    StudioOption { value: "transparent", label: "Transparent", hint: "Minimal open surfaces blending directly into the chat canvas" },
    StudioOption { value: "subtle", label: "Subtle Surface", hint: "Soft whisper-tinted secondary surface fill" },
    StudioOption { value: "card", label: "Card Surface", hint: "Distinct solid card background for composer, blocks & notices" },
    StudioOption { value: "elevated", label: "Elevated", hint: "Slightly lifted surface contrast with crisp shadow depth" },
    StudioOption { value: "tinted", label: "Accent Wash", hint: "Ultra-subtle 4% global accent wash blended into surfaces" },
];

pub(crate) const OPT_CHATCN_COMPOSER_CHROME_BORDER: &[StudioOption] = &[
    StudioOption { value: "inherit", label: "Inherit Chat Page", hint: "Follows Chat Page border style (Default)" },
    StudioOption { value: "none", label: "Borderless", hint: "Remove composer outer border completely" },
    StudioOption { value: "ultra_thin", label: "Very Thin (0.5px)", hint: "Ultra-delicate 0.5px razor hairline border" },
    StudioOption { value: "hairline", label: "Hairline", hint: "Crisp 1px neutral border" },
    StudioOption { value: "crisp", label: "Strong Edge", hint: "Higher-contrast border ring" },
    StudioOption { value: "accent_tint", label: "Accent Tint", hint: "Subtle theme accent border" },
];

pub(crate) const OPT_CHATCN_COMPOSER_CHROME_BG: &[StudioOption] = &[
    StudioOption { value: "inherit", label: "Inherit Chat Page", hint: "Follows Chat Page surface fill (Default)" },
    StudioOption { value: "transparent", label: "Transparent", hint: "Open transparent prompt box" },
    StudioOption { value: "subtle", label: "Subtle Surface", hint: "Soft neutral background" },
    StudioOption { value: "card", label: "Solid Card", hint: "Crisp solid card fill" },
    StudioOption { value: "elevated", label: "Elevated", hint: "Slightly lifted surface fill" },
    StudioOption { value: "tinted", label: "Accent Wash", hint: "Subtle theme accent wash" },
];

pub(crate) const OPT_CHATCN_TRACE_VARIANT: &[StudioOption] = &[
    StudioOption { value: "chatcn", label: "ChatCN Trace", hint: "Clean vertical ChatCN execution trace timeline (Default)" },
    StudioOption { value: "chatcn_trace_group", label: "ChatCN Trace Group", hint: "Collapsible summary container grouping consecutive multi-step tool executions" },
    StudioOption { value: "shadcn_trace", label: "shadcn Trace", hint: "Structured New-York collapsible span trace card with status badges & output inspector" },
    StudioOption { value: "aui_tool_timeline", label: "Assistant-UI Tool Timeline", hint: "Assistant-UI elements/tool-timeline vertical execution timeline with latency stats" },
    StudioOption { value: "aui_run_activity", label: "Assistant-UI Run Activity", hint: "Assistant-UI elements/run-activity live streaming step log & phase pill" },
    StudioOption { value: "kokonut_tool_calls", label: "KokonutUI AI Tool Calls", hint: "KokonutUI overlapping circular icon stack & folding tool trace rail" },
    StudioOption { value: "beui_agent_activity", label: "BeUI Agent Activity", hint: "@beui/agent-activity spring-gliding chronological trace & tool stream" },
    StudioOption { value: "ai_elements_cot", label: "AI Elements Chain of Thought", hint: "shadcn/ui AI Elements step-by-step Chain of Thought trace spine with node icons" },
];

pub(crate) const OPT_CHATCN_TRACE_GROUP_VARIANT: &[StudioOption] = &[
    StudioOption { value: "chatcn", label: "ChatCN Trace Group", hint: "Collapsible ChatCN multi-step summary group (Default)" },
    StudioOption { value: "beui_agent_activity", label: "BeUI Agent Activity", hint: "@beui/agent-activity gliding activity group with spring viewport & duration summary" },
    StudioOption { value: "aui_run_activity", label: "Assistant-UI Run Activity", hint: "Assistant-UI grouped execution run feed with live counters" },
];

pub(crate) const OPT_CHATCN_TRACE_DENSITY: &[StudioOption] = &[
    StudioOption { value: "default", label: "Default", hint: "Comfortable row height and spacing for multi-step traces" },
    StudioOption { value: "compact", label: "Compact", hint: "Tighter vertical density for long agent tool runs" },
];

pub(crate) const OPT_CHATCN_COST_VARIANT: &[StudioOption] = &[
    StudioOption { value: "message", label: "Inline Message", hint: "Quiet tabular cost readout tucked in turn metadata" },
    StudioOption { value: "run", label: "Run Breakdown", hint: "Expandable run-level token & cost breakdown pill" },
    StudioOption { value: "beui_pro_credits", label: "BeUI Pro Agent Credits", hint: "@beui-pro/agent-chat-credits budget bar & expandable token/USD breakdown" },
];

pub(crate) const OPT_CHATCN_FILE_CARD_VARIANT: &[StudioOption] = &[
    StudioOption { value: "default", label: "ChatCN Full Card", hint: "Filename, MIME metadata, size & preview/download actions" },
    StudioOption { value: "chatcn_attachment", label: "ChatCN Attachment", hint: "ChatCN attachment tile with crisp icon/thumbnail preview, filename, byte size & hover remove" },
    StudioOption { value: "compact", label: "ChatCN Compact Pill", hint: "Dense single-row file chip for attachments" },
    StudioOption { value: "uistacks_attachment", label: "UIStacks Attachment", hint: "UIStacks tactile attachment card with icon badge, metadata & quick remove" },
    StudioOption { value: "beui_file_tree", label: "BeUI File Tree", hint: "@beui/file-tree springing collapsible file & folder browser with gliding selection" },
];

pub(crate) const OPT_COMPOSER_ATTACHMENTS_VARIANT: &[StudioOption] = &[
    StudioOption { value: "aui_composer_attachments", label: "Assistant-UI Composer Attachments", hint: "Assistant-UI elements/composer-attachments image thumbnails with click-to-zoom lightbox & file/folder tiles (Default)" },
    StudioOption { value: "chatcn_attachment", label: "ChatCN Attachment", hint: "Official ChatCN Attachment tiles with clean preview thumbnail, type badge, byte size & quick remove" },
    StudioOption { value: "chatcn_file_cards", label: "ChatCN Compact File Cards", hint: "Compact ChatCN FileCard strip with MIME badges, byte size & quick remove" },
    StudioOption { value: "uistacks_attachments", label: "UIStacks Attachment Strip", hint: "UIStacks tactile attachment cards with icon tiles & path metadata" },
    StudioOption { value: "minimal_pills", label: "Minimal Inline Pills", hint: "Dense single-row monospace pills with mini image previews" },
];

pub(crate) const OPT_COMPOSER_AUTOCOMPLETE_STYLE: &[StudioOption] = &[
    StudioOption { value: "muted_ghost", label: "Muted Ghost (Default)", hint: "Clean translucent neutral ghost completion matching your active typography" },
    StudioOption { value: "italic_whisper", label: "Italic Whisper", hint: "Subtle italicized ghost continuation distinguishing draft suggestion from typed text" },
    StudioOption { value: "accent_tint", label: "Accent Tint", hint: "Soft theme-accent tinted completion echoing your active global accent" },
    StudioOption { value: "shimmer_hint", label: "Shimmer Sweep", hint: "Gentle kinetic light sweep gliding across the suggested completion" },
    StudioOption { value: "underline_draft", label: "Dashed Underline", hint: "Ghost text with a subtle dashed accent underline indicating Tab acceptance" },
];

pub(crate) const OPT_COMPOSER_AUTOCOMPLETE_HINT: &[StudioOption] = &[
    StudioOption { value: "tab_pill", label: "Tab Keycap (Default)", hint: "Compact inline `Tab` badge following the ghost completion" },
    StudioOption { value: "arrow_pill", label: "Arrow Keycap (→)", hint: "Ultra-compact directional arrow badge" },
    StudioOption { value: "source_pill", label: "Tab + Engine Source", hint: "Shows `Tab · History / Workspace / Suggest / AI` next to the completion" },
    StudioOption { value: "hidden", label: "Hidden", hint: "Pure ghost text with zero trailing keycap badge" },
];

pub(crate) const OPT_PROMPT_VOICE_MIC_VARIANT: &[StudioOption] = &[
    StudioOption { value: "ghost_icon", label: "Ghost Mic Icon (Default)", hint: "Quiet toolbar microphone trigger blending into composer actions" },
    StudioOption { value: "chatcn_dictation_button", label: "ChatCN Dictation Button", hint: "ChatCN dictation-button trigger with concentric live acoustic ring, listening pill & instant stop square" },
    StudioOption { value: "soft_pill", label: "Labeled Voice Pill", hint: "Compact pill showing Mic icon + Voice label & recording timer" },
    StudioOption { value: "accent_orb", label: "Accent Tint Orb", hint: "Circular subtle theme-accent microphone orb" },
    StudioOption { value: "waveform_pill", label: "Live Waveform Pill", hint: "Compact dictation capsule with animated 3-bar accent waveform while recording" },
    StudioOption { value: "morph_voice_pill", label: "Morph Voice Input", hint: "Circular mic pill that morphs smoothly into a rotating accent stop square, 12-bar frequency wave & MM:SS timer" },
    StudioOption { value: "beui_voice_note", label: "BeUI Voice Note", hint: "Spring-unfolding full-width composer bar with discard, pulsing timer, left-scrolling waveform & send trigger" },
    StudioOption { value: "composer_deck_recorder", label: "Full-Composer Voice Deck", hint: "Swaps the composer textarea into a centered pulsing timer + full-width 32-bar reactive waveform deck" },
    StudioOption { value: "assistant_ui_composer_voice", label: "Assistant-UI Composer Voice", hint: "Minimal inline 14-bar voice composer row with pulsing dot, live interim preview & shimmering Transcribing state" },
    StudioOption { value: "tweenly_ai_recorder", label: "Tweenly AI Recorder", hint: "Spring recorder capsule with live waveform, pause/resume, cancel & scrubbable playback review row before transcribing" },
    StudioOption { value: "breeze_murmur", label: "Breeze Murmur", hint: "@breeze/murmur serene breathing acoustic murmur pill with soft harmonic ripple rings & live cosine waveform" },
];

pub(crate) const OPT_PROMPT_VOICE_MIC_ANIMATION: &[StudioOption] = &[
    StudioOption { value: "eq_bars", label: "Frequency Bars (Default)", hint: "Live 12-bar reactive acoustic equalizer responding to voice volume" },
    StudioOption { value: "ribbon_wave", label: "Sine Ribbon", hint: "Fluid harmonic SVG wave gliding smoothly across the recording pill" },
    StudioOption { value: "dot_matrix", label: "Acoustic Dots", hint: "Rhythmic 8-dot bouncing equalizer pulsing in sync with speech" },
    StudioOption { value: "pulse_rings", label: "Pulse Rings", hint: "Concentric expanding accent radar ripples radiating from the mic core" },
    StudioOption { value: "mirror_wave", label: "Center Mirror", hint: "Symmetric center-out acoustic spectrum expanding from the midpoint" },
    StudioOption { value: "orbit_halo", label: "Orbit Halo", hint: "Breathing accent halo with dual orbiting acoustic nodes" },
    StudioOption { value: "minimal_pulse", label: "Minimal Pulse", hint: "Quiet breathing accent indicator dot paired with a crisp timer" },
];

pub(crate) const OPT_PROMPT_VOICE_MIC_IDLE_ICON: &[StudioOption] = &[
    StudioOption { value: "mic", label: "Microphone (Default)", hint: "Classic condenser microphone icon" },
    StudioOption { value: "audio_lines", label: "Audio Lines", hint: "Vertical live voice waveform lines" },
    StudioOption { value: "waveform", label: "Soundwave Bars", hint: "Compact symmetric 5-bar acoustic icon" },
    StudioOption { value: "broadcast", label: "Broadcast Waves", hint: "Concentric studio voice emission arcs" },
    StudioOption { value: "sparkle_mic", label: "Voice Spark", hint: "Expressive AI voice sparkle trigger" },
    StudioOption { value: "record_dot", label: "Record Orb", hint: "Minimal studio record circle glyph" },
];

pub(crate) const OPT_PROMPT_VOICE_MIC_ACTIVE_ICON: &[StudioOption] = &[
    StudioOption { value: "rotating_square", label: "Spinning Square (Default)", hint: "Smoothly rotating rounded accent stop square" },
    StudioOption { value: "solid_square", label: "Solid Stop Square", hint: "Crisp static stop square glyph" },
    StudioOption { value: "stop_circle", label: "Stop Circle", hint: "Outlined circular stop control" },
    StudioOption { value: "pulsing_dot", label: "Live Record Dot", hint: "Breathing live recording dot with soft accent halo" },
    StudioOption { value: "pause_bars", label: "Pause Bars", hint: "Clean dual vertical pause bars" },
    StudioOption { value: "check_done", label: "Done Check", hint: "Completion checkmark to finish dictation" },
];

pub(crate) const OPT_CHATCN_AGENT_CARD_VARIANT: &[StudioOption] = &[
    StudioOption { value: "card", label: "Profile Card", hint: "Rich card with monogram, model, status badge & tool chips" },
    StudioOption { value: "row", label: "Compact Row", hint: "Single horizontal strip for rosters and handoffs" },
    StudioOption { value: "ai_elements_agent", label: "AI Elements Agent", hint: "shadcn/ui AI Elements agent header, model badge, instructions & tool list" },
];

pub(crate) const OPT_CHATCN_INLINE_CODE_VARIANT: &[StudioOption] = &[
    StudioOption { value: "pill", label: "Surface Pill", hint: "Subtle neutral surface monospace badge with click-to-copy (Default)" },
    StudioOption { value: "accent", label: "Accent Tint Badge", hint: "Warm accent-tinted inline code badge with accent text" },
    StudioOption { value: "accent_solid", label: "Accent Filled Pill", hint: "High-contrast solid theme-accent badge pill" },
    StudioOption { value: "outline_chip", label: "Hairline Outline Chip", hint: "Transparent monospace badge with crisp hairline border" },
    StudioOption { value: "plain", label: "Minimal Mono", hint: "Clean borderless monospace span blending into prose" },
];

pub(crate) const OPT_CHATCN_TABLE_VARIANT: &[StudioOption] = &[
    StudioOption { value: "default", label: "ChatCN Clean Rules", hint: "Crisp horizontal rules and sticky header (Default)" },
    StudioOption { value: "aui_data_table", label: "Assistant-UI Data Table", hint: "Assistant-UI sortable formatted data table with numeric alignment & badges" },
    StudioOption { value: "halaska_table", label: "Halaska Table (Rich / Mono)", hint: "Halaska clean data table supporting rich avatar/badge cells and tabular numbers" },
    StudioOption { value: "uistacks_streaming_table", label: "UIStacks Streaming Table", hint: "UIStacks animated streaming table with staggered row reveal & quick filter" },
    StudioOption { value: "easeui_table", label: "EaseUI Resizable Table", hint: "EaseUI crisp data table with sort arrows & draggable column widths" },
    StudioOption { value: "striped", label: "Zebra Striped", hint: "Alternating subtle row tinting for wide metrics tables" },
    StudioOption { value: "bordered", label: "Framed Grid", hint: "Structured vertical and horizontal grid dividers" },
];

pub(crate) const OPT_CHATCN_SNIPPET_VARIANT: &[StudioOption] = &[
    StudioOption { value: "chatcn", label: "ChatCN Snippet", hint: "Compact copyable shell command strip (Default)" },
    StudioOption { value: "aimran_copy_command", label: "AIMRAN Copy Command", hint: "AIMRAN sweeping highlight across command with self-drawing SVG checkmark" },
    StudioOption { value: "halaska_copy_input", label: "Halaska CopyInput", hint: "Halaska labeled copyable input strip with instant select-all & copy confirmation" },
    StudioOption { value: "ai_elements_snippet", label: "AI Elements Snippet", hint: "shadcn/ui AI Elements input-group command bar with copy icon" },
];

pub(crate) const OPT_CHATCN_CHANGED_FILES_VARIANT: &[StudioOption] = &[
    StudioOption { value: "card", label: "ChatCN Card", hint: "Framed review list with +add/-del change bars (Default)" },
    StudioOption { value: "beui_file_tree", label: "BeUI File Tree", hint: "@beui/file-tree springing interactive folder & file tree with gliding highlight" },
    StudioOption { value: "aui_file_tree", label: "Assistant-UI File Tree", hint: "Assistant-UI elements/file-tree interactive hierarchical workspace directory tree" },
    StudioOption { value: "plain", label: "ChatCN Plain", hint: "Borderless embedded list for side panels" },
    StudioOption { value: "ai_elements_file_tree", label: "AI Elements File Tree", hint: "shadcn/ui AI Elements collapsible folder/file workspace tree" },
];

pub(crate) const OPT_CHATCN_TEST_RESULTS_VARIANT: &[StudioOption] = &[
    StudioOption { value: "chatcn", label: "ChatCN Test Suite", hint: "Filterable suite tree with inline failure stack traces (Default)" },
    StudioOption { value: "ai_elements_tests", label: "AI Elements Test Results", hint: "shadcn/ui AI Elements progress bar + pass/fail badge summary" },
    StudioOption { value: "compact", label: "Compact Summary", hint: "Single-pass compact status strip showing pass/fail totals" },
];

pub(crate) const OPT_CHATCN_STACK_TRACE_VARIANT: &[StudioOption] = &[
    StudioOption { value: "card", label: "ChatCN Card", hint: "Framed stack inspector folding vendor frames (Default)" },
    StudioOption { value: "compact", label: "ChatCN Compact", hint: "Minimal inline frame list for embedding" },
    StudioOption { value: "ai_elements_stack", label: "AI Elements Stack Trace", hint: "shadcn/ui AI Elements collapsible error header with copy & frame paths" },
];

pub(crate) const OPT_CHATCN_PLAN_VARIANT: &[StudioOption] = &[
    StudioOption { value: "chatcn", label: "ChatCN Plan", hint: "Numbered execution plan with step states (Default)" },
    StudioOption { value: "aui_agent_plan", label: "Assistant-UI Agent Plan", hint: "Assistant-UI elements/agent-plan structured milestone tracker with progress bar" },
    StudioOption { value: "kokonut_plan", label: "KokonutUI AI Plan", hint: "KokonutUI collapsible milestone plan card with progress bar & step counts" },
    StudioOption { value: "uistacks_plan_card", label: "UIStacks Plan Card", hint: "UIStacks milestone plan card with progress bar & step status badges" },
    StudioOption { value: "ai_elements_plan", label: "AI Elements Plan", hint: "shadcn/ui AI Elements collapsible plan card with shimmering title" },
    StudioOption { value: "kobra_plan_card", label: "Kobra Plan Card", hint: "Kobra numbered roadmap card with subtle step timeline" },
];

pub(crate) const OPT_CHATCN_TASK_VARIANT: &[StudioOption] = &[
    StudioOption { value: "chatcn", label: "ChatCN Task Row", hint: "Expandable task row with elapsed duration (Default)" },
    StudioOption { value: "ai_elements_task", label: "AI Elements Task", hint: "shadcn/ui AI Elements collapsible task trace with file badges" },
];

pub(crate) const OPT_CHATCN_CHECKPOINT_VARIANT: &[StudioOption] = &[
    StudioOption { value: "chatcn", label: "ChatCN Checkpoint", hint: "Restore marker with changed-file diff counts (Default)" },
    StudioOption { value: "ai_elements_checkpoint", label: "AI Elements Checkpoint", hint: "shadcn/ui AI Elements inline bookmark divider with Restore button" },
    StudioOption { value: "compact_button", label: "Compact Action Popover", hint: "Quiet rewind icon button inside the turn action bar" },
];

pub(crate) const OPT_CHATCN_COMMIT_VARIANT: &[StudioOption] = &[
    StudioOption { value: "chatcn", label: "ChatCN Commit Card", hint: "Branch receipt with file list and status badge (Default)" },
    StudioOption { value: "ai_elements_commit", label: "AI Elements Commit", hint: "shadcn/ui AI Elements collapsible commit hash, copy & diff stats" },
];

pub(crate) const OPT_CHATCN_QUESTIONNAIRE_VARIANT: &[StudioOption] = &[
    StudioOption { value: "minimal_clean", label: "Clean Icon List (No Lines)", hint: "Lineless option rows with circle/check/sparkle icons, soft hover highlight & inline input" },
    StudioOption { value: "minimal_hairline", label: "Hairline + Icons", hint: "Hairline-divided rows with circle/check/sparkle icons, inline input & Confirm trigger" },
    StudioOption { value: "minimal_pills", label: "Choice Icon Pills", hint: "Tactile rounded choice pills with check & sparkle icons matching the Feedback UI" },
    StudioOption { value: "minimal_rail", label: "Accent Rail (No Lines)", hint: "Quiet left theme-accent rail framing lineless icon option rows" },
    StudioOption { value: "minimal_terminal", label: "Mono Prompt + Icons", hint: "Developer-native terminal icon prompt with [1]/[2] choices & › input" },
    StudioOption { value: "drawer_option_clean", label: "Clean Detailed Rows (No Lines)", hint: "Lineless radio/checkbox rows with recommended chip & 1-line descriptions" },
    StudioOption { value: "drawer_option_list", label: "Hairline Detailed Rows", hint: "Hairline-divided rows with radio/checkbox icons, recommended chip & 1-line descriptions" },
    StudioOption { value: "drawer_wizard_step", label: "Stepped Icon Pills", hint: "Slim step indicator dots with numbered choice pills & Back / Next icon triggers" },
];

pub(crate) const OPT_CHATCN_RETRIEVED_CHUNKS_VARIANT: &[StudioOption] = &[
    StudioOption { value: "score", label: "Sorted by Relevance", hint: "Highest similarity chunks first with cutoff line (Default)" },
    StudioOption { value: "aui_retrieval_chunks", label: "Assistant-UI Retrieval Chunks", hint: "Assistant-UI elements/retrieval-chunks similarity meters & expandable excerpts" },
    StudioOption { value: "rank", label: "Retrieval Order", hint: "Original rank order returned by the vector/FTS retriever" },
    StudioOption { value: "compact", label: "Compact Passages", hint: "2-line clamped passages for denser RAG audits" },
];

pub(crate) const OPT_CHATCN_BACKGROUND_RUN_VARIANT: &[StudioOption] = &[
    StudioOption { value: "card", label: "ChatCN Run Card", hint: "Full status card with progress edge and Open/Cancel actions (Default)" },
    StudioOption { value: "row", label: "ChatCN Compact Row", hint: "Dense single-row run item for lists and sidebars" },
    StudioOption { value: "ai_elements_queue", label: "AI Elements Queue", hint: "shadcn/ui AI Elements collapsible background task queue" },
];

pub(crate) const OPT_AI_ELEMENTS_INSPECTOR_VARIANT: &[StudioOption] = &[
    StudioOption { value: "schema", label: "API Schema Display", hint: "shadcn/ui AI Elements HTTP method + typed schema field viewer (Default)" },
    StudioOption { value: "env", label: "Environment Variables", hint: "shadcn/ui AI Elements masked secret & env variable inspector" },
    StudioOption { value: "package", label: "Package Info", hint: "shadcn/ui AI Elements dependency version upgrade card" },
];

pub(crate) const OPT_CHATCN_SYSTEM_NOTICE_VARIANT: &[StudioOption] = &[
    StudioOption { value: "chatcn", label: "ChatCN Notice", hint: "Subtle inline notice strip for session & compaction events (Default)" },
    StudioOption { value: "beui_alert", label: "BeUI Alert", hint: "@beui/alert spring-entering semantic status alert card" },
];

pub(crate) const OPT_CHATCN_SAFETY_NOTICE_VARIANT: &[StudioOption] = &[
    StudioOption { value: "chatcn", label: "ChatCN Safety Notice", hint: "Calm safety policy banner with suggested alternatives (Default)" },
    StudioOption { value: "beui_alert", label: "BeUI Alert", hint: "@beui/alert spring-entering semantic warning card" },
];

pub(crate) const OPT_CHATCN_AGENT_NOTIFICATION_VARIANT: &[StudioOption] = &[
    StudioOption { value: "chatcn", label: "ChatCN Notification", hint: "Clean floating card for completed background runs & subagents (Default)" },
    StudioOption { value: "beui_animated_toast_stack", label: "BeUI Animated Toast Stack", hint: "@beui/animated-toast-stack spring-expanding interactive toast stack" },
];

pub(crate) const OPT_ACTIVITY_BADGES_POSITION: &[StudioOption] = &[
    StudioOption { value: "under_header", label: "Under Header", hint: "Display Turn Activity, Skills, Workflows, Memory & Graph badges right below the Zenko header (Default)" },
    StudioOption { value: "in_header", label: "In Header Row", hint: "Compact Turn Activity badges inline alongside the model & orchestrator pill in the header" },
    StudioOption { value: "above_footer", label: "Above Footer", hint: "Display Turn Activity badges at the bottom of the assistant message above actions" },
    StudioOption { value: "below_footer", label: "Below Footer", hint: "Display Turn Activity badges neatly beneath the message actions & token metadata footer" },
    StudioOption { value: "hidden", label: "Hidden", hint: "Hide turn activity, skill, workflow, memory & graph badges" },
];

pub(crate) const OPT_CHATCN_MEMORY_CHIP_VARIANT: &[StudioOption] = &[
    StudioOption { value: "chatcn", label: "ChatCN Memory Chip", hint: "ChatCN self-improvement, skill & memory recall pills with expandable view (Default)" },
    StudioOption { value: "aui_memory_chips", label: "Assistant-UI Memory Chips", hint: "Assistant-UI elements/memory-chips expandable vault & learned-fact chips" },
    StudioOption { value: "beui_animated_badge", label: "BeUI Animated Badges", hint: "BeUI animated kinetic status badges for loaded skills, memory updates & graph nodes" },
    StudioOption { value: "pill_glow", label: "Soft Accent Pill", hint: "Subtle accent-tinted recall badge with category icon & mutation status" },
    StudioOption { value: "minimal_outline", label: "Hairline Outline", hint: "Quiet monochrome hairline recall chip matching model badges" },
    StudioOption { value: "segmented_tag", label: "Split Kind Tag", hint: "Two-part `SKILL | memory` structured recall tag with update indicator" },
];

pub(crate) const OPT_CHATCN_ERROR_STATE_VARIANT: &[StudioOption] = &[
    StudioOption { value: "drawer_recovery_bar", label: "Minimal Icon Bar", hint: "Single-row status icon, concise reason, cooldown chip & rounded Retry / Switch / Dismiss pills (Default)" },
    StudioOption { value: "drawer_diagnostic", label: "Expandable Log + Copy", hint: "Concise icon bar with collapsible mono payload disclosure & Copy / Retry icon pills" },
    StudioOption { value: "drawer_minimal_strip", label: "Quiet Inline Strip", hint: "Ultra-slim muted line with ghost icon Retry / Model / Dismiss triggers" },
    StudioOption { value: "drawer_accent_rail", label: "Accent Rail Bar", hint: "Left theme-accent hairline rail framing the minimal icon recovery bar" },
];

pub(crate) const OPT_PLAN_GATE_DRAWER_STYLE: &[StudioOption] = &[
    StudioOption { value: "drawer_plan_bar", label: "Minimal Icon Bar", hint: "Single-row Shield icon, step count chip & rounded Exit / Approve & Run pills (Default)" },
    StudioOption { value: "drawer_plan_checklist", label: "Status Icon Chips", hint: "Read-only & step count icon pills paired with Balanced / Approve & Run triggers" },
    StudioOption { value: "drawer_compact_mono", label: "Compact Mono Strip", hint: "Ultra-slim Compass icon monospace strip with compact icon triggers" },
    StudioOption { value: "drawer_accent_rail", label: "Accent Rail Gate", hint: "Left theme-accent hairline rail framing the minimal Plan Mode controls" },
];

pub(crate) const OPT_COMPOSER_QUEUE_STYLE: &[StudioOption] = &[
    StudioOption { value: "drawer_queue_clean", label: "Clean Icon Rows (No Lines)", hint: "Lineless queued rows with branch/index indicators, soft hover highlight & Steer / Remove icons" },
    StudioOption { value: "drawer_queue_rows", label: "Hairline Icon Rows", hint: "Queued prompt rows with subtle horizontal hairline dividers & Steer / Remove icons" },
    StudioOption { value: "drawer_compact_chips", label: "Compact Icon Pills", hint: "Tactile rounded queue & branch pills with inline Steer & Remove icons" },
    StudioOption { value: "drawer_mono_stack", label: "Mono Stack + Icons", hint: "Dense Q1 / Q2 lineless monospace rows with quiet icon-only Steer & Remove triggers" },
    StudioOption { value: "drawer_minimal_strip", label: "Next-Up Single Line", hint: "Ultra-minimal 1-row next queued prompt preview with quick Steer / Drop icons" },
];

pub(crate) const OPT_DRAWER_SWITCHER_STYLE: &[StudioOption] = &[
    StudioOption { value: "minimal_text", label: "Minimal Ghost (Default)", hint: "Borderless icon + label tabs with quiet counter; active tab highlights cleanly without boxes" },
    StudioOption { value: "underline_tabs", label: "Underline Accent", hint: "Borderless tabs with a crisp bottom accent underline marking the active panel" },
    StudioOption { value: "soft_pills", label: "Soft Surface Pills", hint: "Borderless softly filled active pill with quiet transparent inactive tabs" },
    StudioOption { value: "accent_tint", label: "Accent Tint Pills", hint: "Subtle theme-accent wash on the active tab paired with borderless inactive labels" },
    StudioOption { value: "bordered_pills", label: "Hairline Outline", hint: "Crisp 1px bordered active capsule with clean borderless inactive tabs" },
    StudioOption { value: "segmented_bar", label: "Segmented Track", hint: "Compact recessed neutral track housing borderless segmented tabs with an elevated active pill" },
];

pub(crate) const OPT_DRAWER_ANIMATION: &[StudioOption] = &[
    StudioOption { value: "inherit", label: "Inherit Chat Box Menu", hint: "Automatically matches your active Chat Box UI menu open/close transition (Default)" },
    StudioOption { value: "transitions_dropdown", label: "Transitions.dev Dropdown", hint: "Origin-aware directional glide + scale rising smoothly from the composer top edge" },
    StudioOption { value: "spring_pop", label: "Spring Pop", hint: "Energetic physical spring rise & smooth damped collapse" },
    StudioOption { value: "blur_rise", label: "Cross-Blur Rise", hint: "Optical 10px cross-blur dissolving smoothly in & out while gliding" },
    StudioOption { value: "gooey_morph", label: "Gooey Morph", hint: "Elastic liquid stretch & blur morph unfolding smoothly out of the composer" },
    StudioOption { value: "slide_glide", label: "Directional Slide", hint: "Crisp vertical slide glide with smooth height envelope and zero scale distortion" },
    StudioOption { value: "unfold_clip", label: "Clip-Path Unfold", hint: "Architectural curtain unfold & fold-down from the composer seam" },
    StudioOption { value: "instant", label: "Instant (No Motion)", hint: "Zero transition delay for immediate keyboard workflows" },
];

pub(crate) const OPT_DRAWER_BUTTON_SHAPE: &[StudioOption] = &[
    StudioOption { value: "inherit", label: "Inherit Global", hint: "Matches global Buttons & Geometry corner shape automatically (Default)" },
    StudioOption { value: "pill", label: "Pill Capsule", hint: "Smooth fully-rounded capsules matching Zenko Feedback UI" },
    StudioOption { value: "rounded", label: "Soft Rounded", hint: "Clean 8px rounded buttons matching the composer shell" },
    StudioOption { value: "subtle", label: "Crisp Square", hint: "Compact 5px architectural corners for dense tool controls" },
    StudioOption { value: "sharp", label: "Architectural Sharp", hint: "Minimal 2px razor corners for terminal-style precision" },
];

pub(crate) const OPT_DRAWER_BUTTON_STYLE: &[StudioOption] = &[
    StudioOption { value: "inherit", label: "Inherit Global", hint: "Matches global Buttons & Geometry button style, colors & hover physics (Default)" },
    StudioOption { value: "filled", label: "Solid Accent", hint: "Primary button filled with theme accent, subtle hairline secondary controls" },
    StudioOption { value: "soft_tint", label: "Soft Accent Tint", hint: "Quiet accent-tinted primary button with delicate border and zero harsh fill" },
    StudioOption { value: "outline", label: "Minimal Outline", hint: "Hairline bordered buttons with accent stroke on primary action" },
    StudioOption { value: "ghost", label: "Ghost Icon + Label", hint: "Borderless ultra-minimal icon triggers that softly tint on hover" },
];

pub(crate) const OPT_DRAWER_BUTTON_SIZE: &[StudioOption] = &[
    StudioOption { value: "inherit", label: "Inherit Global", hint: "Matches global Buttons & Geometry sizing density (Default)" },
    StudioOption { value: "compact", label: "Compact", hint: "Slim 24px height for minimal vertical footprint" },
    StudioOption { value: "balanced", label: "Balanced", hint: "Crisp 28px tactile height" },
    StudioOption { value: "comfortable", label: "Comfortable", hint: "Roomier 32px touch-friendly buttons" },
];

pub(crate) const OPT_COMPOSER_SHELL: &[StudioOption] = &[
    StudioOption { value: "floating_card", label: "Floating Card", hint: "Elevated sculpted card with hairline edge" },
    StudioOption { value: "pill_capsule", label: "Pill Capsule", hint: "Generous rounded-3xl floating capsule" },
    StudioOption { value: "minimal_bar", label: "Minimal Bar", hint: "Clean flat dock anchored to bottom" },
    StudioOption { value: "glass_dock", label: "Glass Dock", hint: "Translucent frosted blur surface" },
    StudioOption { value: "motion_brew_prompt", label: "Motion-Brew Prompt", hint: "Animated shimmer composer with rolling placeholder & spring edge glow" },
    StudioOption { value: "beui_pro_input", label: "BeUI Pro Agent Input", hint: "Command-deck composer with live thinking strip, crisp elevation & hairline dock" },
];

pub(crate) const OPT_MODEL_PICKER: &[StudioOption] = &[
    StudioOption { value: "drilldown", label: "Provider Drilldown", hint: "Providers list -> click for live models" },
    StudioOption { value: "chatcn_model_picker", label: "ChatCN Model Picker", hint: "Grouped searchable model selector with provider chips, pricing & effort footer" },
    StudioOption { value: "kokonut_model_selector", label: "KokonutUI AI Model Selector", hint: "KokonutUI searchable provider-filter model menu with capability badges" },
    StudioOption { value: "beui_pro_model_picker", label: "BeUI Pro Model Picker", hint: "@beui-pro/model-picker command-deck model filter with provider & context badges" },
    StudioOption { value: "easyui_model_picker", label: "EasyUI Model Picker", hint: "EasyUI quick-filter provider tabs + model list with context-length tags" },
    StudioOption { value: "split_pane", label: "Split Pane", hint: "Side-by-side providers & live models" },
    StudioOption { value: "compact_inline", label: "Compact Tabs", hint: "Provider tabs above searchable models" },
    StudioOption { value: "rareui_picker", label: "RareUI Morph Picker", hint: "Spring clip-path expanding model picker with rolling labels" },
];

pub(crate) const OPT_MODEL_TRIGGER_CHROME: &[StudioOption] = &[
    StudioOption { value: "bordered_filled", label: "Border + Fill", hint: "Hairline pill border with subtle surface background (Default)" },
    StudioOption { value: "border_only", label: "Border Only", hint: "Crisp pill border with transparent background" },
    StudioOption { value: "background_only", label: "Background Only", hint: "Soft filled card pill with no outer border" },
    StudioOption { value: "accent_tint", label: "Accent Tint", hint: "Subtle theme accent tint & hairline border" },
    StudioOption { value: "glass_pill", label: "Frosted Glass", hint: "Translucent blurred pill blending cleanly over animated skins" },
    StudioOption { value: "mono_tag", label: "Mono Tag", hint: "Compact technical monospace label with subtle architectural outline" },
    StudioOption { value: "soft_dot", label: "Minimal Dot", hint: "Borderless minimal trigger with a quiet active accent dot" },
    StudioOption { value: "icon_circle", label: "Minimal Circle Icon", hint: "Circular icon-first button — pairs cleanly with Hover Expand or Icon Only" },
    StudioOption { value: "minimal_bare", label: "Both Hidden", hint: "Zero border and zero background — pure minimal label" },
];

pub(crate) const OPT_SEND_SHAPE: &[StudioOption] = &[
    StudioOption { value: "rounded_square", label: "Rounded Square", hint: "Crisp 10px square action button" },
    StudioOption { value: "chatcn_send", label: "ChatCN Send Button", hint: "Tactile ChatCN submit/stop morph button with keycap hint" },
    StudioOption { value: "circle", label: "Circle Orb", hint: "Full circular send button" },
    StudioOption { value: "pill_label", label: "Labeled Pill", hint: "Pill button with Send label" },
];

pub(crate) const OPT_SEND_ICON: &[StudioOption] = &[
    StudioOption { value: "arrow_up", label: "Arrow Up", hint: "Clean vertical submit arrow" },
    StudioOption { value: "send", label: "Paper Plane", hint: "Classic send plane glyph" },
    StudioOption { value: "sparkles", label: "Spark", hint: "Agentic spark glyph" },
    StudioOption { value: "corner_up", label: "Return Key", hint: "Keyboard return glyph" },
];

pub(crate) const OPT_CONTEXT_METER: &[StudioOption] = &[
    StudioOption { value: "progress_ring", label: "Progress Ring", hint: "Circular ring + exact token ratio" },
    StudioOption { value: "chatcn_context_meter", label: "ChatCN Context Meter", hint: "Segmented ChatCN context bar with percentage readout & hover breakdown" },
    StudioOption { value: "uistacks_meter", label: "UIStacks Context Meter", hint: "Crisp segmented capacity pill with tabular headroom, hover tiers & compaction mark" },
    StudioOption { value: "smoothui_meter", label: "SmoothUI AI Meter", hint: "SmoothUI threshold ring with hover context breakdown" },
    StudioOption { value: "kokonut_meter", label: "KokonutUI Bayer Meter", hint: "4×4 Bayer-dithered segmented breakdown bar with live tier inspection" },
    StudioOption { value: "beui_pro_meter", label: "BeUI Pro Context Meter", hint: "Multi-segment arc & stacked tier capacity bar with auto-compaction marker" },
    StudioOption { value: "motion_brew_ring", label: "Motion-Brew Ring", hint: "Segmented dial indicator inspired by Motion-Brew UsageRing" },
    StudioOption { value: "linear_bar", label: "Linear Meter", hint: "Compact horizontal usage bar" },
    StudioOption { value: "compact_text", label: "Minimal Text", hint: "Monospace token count only" },
    StudioOption { value: "hidden", label: "Hidden", hint: "Hide context meter from composer" },
];

pub(crate) const OPT_THINKING_SELECTOR_STYLE: &[StudioOption] = &[
    StudioOption { value: "grid_pills", label: "Signal Grid Pills (Default)", hint: "5-column Auto / Fast / Balanced / Deep / Max selector with signal bars" },
    StudioOption { value: "aicss_reasoning_effort", label: "AICSS Reasoning Effort", hint: "aicss.dev segmented effort bar with sliding spring pill & signal depth meter" },
    StudioOption { value: "magnetic_tick_slider", label: "Calibrated Tick Ruler", hint: "Precision major/minor tick ruler with glowing magnetic needle thumb & Fast / Balanced / Deep / Max stops" },
    StudioOption { value: "thermal_flame_slider", label: "Thermal Flame Capsule", hint: "Dynamic slate-to-amber-to-flame effort capsule with detent dots & glowing ember Max cap" },
    StudioOption { value: "transitions_magnetic_slider", label: "Transitions.dev Magnetic Slider", hint: "Transitions.dev magnetic spring-snapping slider with 1:1 pointer tracking" },
    StudioOption { value: "breeze_dot_slider", label: "Breeze Dot Slider", hint: "@breeze/dot-slider 3-row LED dot-matrix capsule bar with clickable Auto / Fast / Balanced / Deep / Max stops below" },
    StudioOption { value: "chatcn_reasoning_effort", label: "ChatCN Reasoning Effort", hint: "Crisp segmented effort bar with active accent pill & token-depth bars" },
    StudioOption { value: "uistacks_effort_slider", label: "UIStacks Effort Slider", hint: "Tactile spring-snapping effort slider with detents & live depth readout" },
];

/// Declarative curated icons available for Chat Projects / Folders (served via `/api/bootstrap`).
pub const CHAT_PROJECT_ICON_OPTIONS: &[StudioOption] = &[
    StudioOption { value: "folder", label: "Folder", hint: "Classic project folder" },
    StudioOption { value: "code", label: "Code", hint: "Engineering & codebases" },
    StudioOption { value: "rocket", label: "Launch", hint: "Ship, releases & sprints" },
    StudioOption { value: "briefcase", label: "Work", hint: "Client & work initiatives" },
    StudioOption { value: "flask", label: "Research", hint: "Experiments & R&D" },
    StudioOption { value: "book", label: "Docs", hint: "Writing, notes & study" },
    StudioOption { value: "globe", label: "Web", hint: "Web scraping & browsing" },
    StudioOption { value: "terminal", label: "Ops", hint: "DevOps, CLI & servers" },
    StudioOption { value: "sparkles", label: "Ideas", hint: "Brainstorming & creative" },
    StudioOption { value: "database", label: "Data", hint: "Databases & analytics" },
    StudioOption { value: "layers", label: "Design", hint: "UI, systems & architecture" },
    StudioOption { value: "bookmark", label: "Saved", hint: "Reference & pinned topics" },
];

pub(crate) const OPT_CONTEXT_METER_CHROME: &[StudioOption] = &[
    StudioOption { value: "bordered_filled", label: "Border + Fill", hint: "Hairline pill border with subtle tinted background (Default)" },
    StudioOption { value: "border_only", label: "Border Only", hint: "Crisp pill border with transparent background" },
    StudioOption { value: "background_only", label: "Background Only", hint: "Soft filled pill with no outer border" },
    StudioOption { value: "minimal_bare", label: "Both Hidden", hint: "Zero border and zero background — pure minimal meter" },
];

pub(crate) const OPT_ACTION_PILLS: &[StudioOption] = &[
    StudioOption { value: "soft_tint", label: "Soft Tint", hint: "Subtle accent-tinted pill badges" },
    StudioOption { value: "outline", label: "Crisp Outline", hint: "Hairline bordered pills" },
    StudioOption { value: "ghost", label: "Quiet Ghost", hint: "Borderless hover-revealed pills" },
    StudioOption { value: "solid_chip", label: "Solid Chip", hint: "Raised matte surface chips" },
];

pub(crate) const OPT_SIDEBAR_FRAME: &[StudioOption] = &[
    StudioOption { value: "flush_border", label: "Flush Panel", hint: "Full-height panel with hairline border" },
    StudioOption { value: "floating_card", label: "Floating Card", hint: "Detached inset card with rounded corners" },
    StudioOption { value: "compact_rail", label: "Compact Width", hint: "Narrower 224px minimal rail" },
    StudioOption { value: "motion_brew_nav", label: "Motion-Brew Nav", hint: "Collapsible spring rail with animated hover icons & sliding pill" },
    StudioOption { value: "responsive_sidebar", label: "Responsive Glass Sidebar", hint: "Frosted translucent collapsible sidebar with smooth width transition & keyboard nav" },
];

pub(crate) const OPT_NEW_SESSION: &[StudioOption] = &[
    StudioOption { value: "vermilion_soft", label: "Accent Tint", hint: "Soft accent outline CTA" },
    StudioOption { value: "solid_primary", label: "Solid Primary", hint: "High-contrast filled accent CTA" },
    StudioOption { value: "outline_minimal", label: "Minimal Outline", hint: "Neutral hairline button" },
    StudioOption { value: "pill_soft", label: "Soft Pill", hint: "Full pill rounded CTA" },
];

pub(crate) const OPT_SESSION_ITEM: &[StudioOption] = &[
    StudioOption { value: "soft_fill", label: "Soft Fill", hint: "Subtle translucent active highlight" },
    StudioOption { value: "left_accent_bar", label: "Accent Bar", hint: "Crisp 2px accent indicator on active item" },
    StudioOption { value: "bordered_card", label: "Bordered Row", hint: "Subtle bordered active session card" },
    StudioOption { value: "minimal_text", label: "Minimal Text", hint: "Clean typography-only highlight" },
];

pub(crate) const OPT_DOCK_SHELL: &[StudioOption] = &[
    StudioOption { value: "floating_capsule", label: "Floating Capsule", hint: "Elevated vertical rounded pill dock" },
    StudioOption { value: "attached_rail", label: "Attached Rail", hint: "Full-height docked right border rail" },
    StudioOption { value: "glass_pill", label: "Frosted Glass", hint: "Translucent blurred glass capsule" },
    StudioOption { value: "vengeance_glass_dock", label: "VengeanceUI Glass Dock", hint: "Frosted specular glass dock with directional spring-gliding tooltip" },
    StudioOption { value: "skiper98_vtooltip", label: "Skiper98 Vertical Tooltip", hint: "Skiper98 vertical dock with clip-path sliding label tooltips" },
    StudioOption { value: "minimal_strip", label: "Minimal Strip", hint: "Borderless quiet icon strip" },
];

pub(crate) const OPT_DOCK_INDICATOR: &[StudioOption] = &[
    StudioOption { value: "vermilion_pill", label: "Accent Glow Pill", hint: "Soft tinted pill with accent border" },
    StudioOption { value: "solid_accent", label: "Solid Accent", hint: "Filled primary square with crisp icon" },
    StudioOption { value: "side_bar", label: "Edge Bar", hint: "Minimal right-edge accent bar" },
    StudioOption { value: "dot_indicator", label: "Minimal Dot", hint: "Subtle accent dot below icon" },
];

pub(crate) const OPT_CHAT_BACKGROUND: &[StudioOption] = &[
    StudioOption { value: "clean", label: "Clean Solid", hint: "Pure matte canvas with zero visual noise" },
    StudioOption { value: "dot_grid", label: "Dot Matrix", hint: "Fine architectural dot pattern" },
    StudioOption { value: "fine_grid", label: "Drafting Grid", hint: "Subtle 28px hairline grid lines" },
    StudioOption { value: "cross_grid", label: "Cross Lattice", hint: "Minimal architectural intersections" },
    StudioOption { value: "top_glow", label: "Horizon Glow", hint: "Soft radial theme wash from the top" },
    StudioOption { value: "bottom_glow", label: "Composer Glow", hint: "Subtle ambient glow behind the input box" },
    StudioOption { value: "vignette", label: "Soft Spotlight", hint: "Gentle elevated center fading into edges" },
    StudioOption { value: "diagonal_hatch", label: "Diagonal Weave", hint: "Ultra-fine 45° architectural weave" },
];

pub(crate) const OPT_CHAT_BACKGROUND_SKIN: &[StudioOption] = &[
    StudioOption { value: "none", label: "None (Clean Canvas)", hint: "No animated background skin or wallpaper image (Default)" },
    StudioOption { value: "rb_gradient_ascii", label: "React Bits · Gradient ASCII", hint: "@react-bits/GradientASCII flowing gradient density field rendered through monospace ASCII glyphs" },
    StudioOption { value: "rb_topography", label: "React Bits · Topography", hint: "@react-bits/Topography animated vector elevation contour lines rippling gently across the canvas" },
    StudioOption { value: "rb_light_tunnel", label: "React Bits · Light Tunnel", hint: "@react-bits/LightTunnel concentric perspective luminous warp rings gliding toward center" },
    StudioOption { value: "rb_scanner", label: "React Bits · Scanner", hint: "@react-bits/Scanner precision optical sweep beams with soft phosphor trail and micro reticle ticks" },
    StudioOption { value: "rb_antigravity", label: "React Bits · Antigravity", hint: "@react-bits/Antigravity weightless levitating geometric motes floating upward in calm currents" },
    StudioOption { value: "rb_pixel_blast", label: "React Bits · Pixel Blast", hint: "@react-bits/PixelBlast quantized square pixel field pulsing with subtle radial interference waves" },
    StudioOption { value: "rb_color_bends", label: "React Bits · Color Bends", hint: "@react-bits/ColorBends fluid sine-warped luminous ribbons bending smoothly across theme tones" },
    StudioOption { value: "rb_particles", label: "React Bits · Particles", hint: "@react-bits/Particles depth-layered drifting constellation nodes with whisper-quiet proximity links" },
    StudioOption { value: "rb_pixel_snow", label: "React Bits · Pixel Snow", hint: "@react-bits/PixelSnow calm drifting pixelated snow motes swaying gently through layered depth" },
    StudioOption { value: "rb_lightning", label: "React Bits · Lightning", hint: "@react-bits/Lightning atmospheric fractal electric arcs flickering subtly with soft ambient glow" },
    StudioOption { value: "rb_galaxy", label: "React Bits · Galaxy", hint: "@react-bits/Galaxy slow-rotating logarithmic spiral starfield glowing around a theme-accent core" },
    StudioOption { value: "rb_dither", label: "React Bits · Dither", hint: "@react-bits/Dither ordered 4×4 Bayer matrix dither waves rolling through liquid procedural noise" },
    StudioOption { value: "rb_letter_glitch", label: "React Bits · Letter Glitch", hint: "@react-bits/LetterGlitch quiet ambient monospace character matrix flickering in subtle accent highlights" },
    StudioOption { value: "breeze_waves", label: "Breeze · Waves", hint: "@breeze/waves multi-layered translucent harmonic waves gliding smoothly across the horizon" },
    StudioOption { value: "breeze_lagoon", label: "Breeze · Lagoon", hint: "@breeze/lagoon calm liquid caustic reflections and softly refracting deep-water light pools" },
    StudioOption { value: "breeze_smoke", label: "Breeze · Smoke", hint: "@breeze/smoke ethereal drifting volumetric smoke plumes tinted softly to your global theme" },
    StudioOption { value: "breeze_silk", label: "Breeze · Silk", hint: "@breeze/silk lustrous pleated diagonal silk fabric folds shifting with delicate specular sheen" },
    StudioOption { value: "breeze_sky", label: "Breeze · Sky", hint: "@breeze/sky serene atmospheric horizon gradient with slow drifting layered cloud wisps" },
    StudioOption { value: "breeze_afterglow", label: "Breeze · Afterglow", hint: "@breeze/afterglow warm twilight horizon band radiating softly upward in your active accent" },
    StudioOption { value: "custom_image", label: "Custom Image", hint: "Upload a local photo/wallpaper or paste an image URL with opacity, blur & readability scrim" },
];

pub(crate) const OPT_BG_MOTION_SPEED: &[StudioOption] = &[
    StudioOption { value: "calm", label: "Ultra Calm", hint: "Meditative very slow drift (28s cycle)" },
    StudioOption { value: "slow", label: "Gentle (Default)", hint: "Aesthetic minimal ambient motion (18s cycle)" },
    StudioOption { value: "normal", label: "Fluid", hint: "Noticeable smooth atmospheric flow (11s cycle)" },
    StudioOption { value: "paused", label: "Static / Paused", hint: "Freeze animated skin into a still aesthetic backdrop" },
];

pub(crate) const OPT_CHAT_LAYOUT: &[StudioOption] = &[
    StudioOption { value: "editorial", label: "Editorial Stream", hint: "Borderless prose + right user cards" },
    StudioOption { value: "chatcn_conversation", label: "ChatCN Conversation", hint: "Structured ChatCN Conversation, Message & MessageParts turn framing" },
    StudioOption { value: "bubble_split", label: "Bubble Split", hint: "Framed cards for both user & agent" },
    StudioOption { value: "terminal_stream", label: "Terminal Stream", hint: "Monospace compact developer stream" },
    StudioOption { value: "uistacks_ai_column", label: "UIStacks AI Column", hint: "Structured single-column workspace stream with turn headers, rail dividers & hairline cards" },
];

pub(crate) const OPT_CONTENT_WIDTH: &[StudioOption] = &[
    StudioOption { value: "narrow", label: "Focused (680px)", hint: "Comfortable narrow reading measure" },
    StudioOption { value: "balanced", label: "Balanced (780px)", hint: "Default editorial column" },
    StudioOption { value: "wide", label: "Wide (960px)", hint: "Extra room for code & tables" },
    StudioOption { value: "xl", label: "Extra Wide (1160px)", hint: "Generous widescreen layout for large tables & diffs" },
    StudioOption { value: "ultra", label: "Ultra Wide (1360px)", hint: "Expansive workspace width for ultrawide monitors" },
    StudioOption { value: "full", label: "Full Width (100%)", hint: "Edge-to-edge full-viewport chat width" },
    StudioOption { value: "custom", label: "Custom Max Width (px)", hint: "Fine-tune exact conversation column width with the pixel slider below" },
];

pub(crate) const OPT_USER_BUBBLE: &[StudioOption] = &[
    StudioOption { value: "soft_card", label: "Soft Card", hint: "Matte card with crisp hairline border (Default)" },
    StudioOption { value: "easeui_bubble", label: "EaseUI Message Bubble", hint: "Speech-tail bubble with directional spring pop-in" },
    StudioOption { value: "pill", label: "Rounded Pill", hint: "Soft capsule pill bubble silhouette" },
    StudioOption { value: "notched_tail", label: "Directional Corner Tail", hint: "Asymmetric bubble with crisp anchored bottom-right speech corner" },
    StudioOption { value: "offset_editorial", label: "Offset Architectural Frame", hint: "Layered offset hard-edge shadow card with crisp editorial geometry" },
    StudioOption { value: "beveled_corner", label: "Chamfered Cut Corner", hint: "Precision 45° top-right beveled corner silhouette" },
];

pub(crate) const OPT_MODEL_BADGE_STYLE: &[StudioOption] = &[
    StudioOption { value: "bordered_chip", label: "Border + Fill", hint: "Framed monospace model badge beside Zenko header (Default)" },
    StudioOption { value: "border_only", label: "Border Only", hint: "Hairline outline with transparent fill" },
    StudioOption { value: "soft_fill", label: "Background Only", hint: "Subtle card tint with zero border" },
    StudioOption { value: "accent_tint", label: "Accent Tint", hint: "Soft global accent highlight badge" },
    StudioOption { value: "minimal_text", label: "Both Hidden (Text Only)", hint: "Clean quiet monospace model text without pill chrome" },
    StudioOption { value: "hidden", label: "Hidden", hint: "Hide model badge from assistant message header" },
];

pub(crate) const OPT_THINKING_STYLE: &[StudioOption] = &[
    StudioOption { value: "collapsible_steps", label: "Collapsible Steps", hint: "Compact 'Completed N steps' disclosure" },
    StudioOption { value: "chatcn_reasoning", label: "ChatCN Reasoning", hint: "Trace-backed collapsible reasoning card with live duration pill & thought rail" },
    StudioOption { value: "kobra_reasoning", label: "Kobra Reasoning Steps", hint: "Structured vertical step timeline with duration chips & live thought rail" },
    StudioOption { value: "transitions_reasoning", label: "Transitions.dev Reasoning Stream", hint: "Masked viewport stepping reasoning lines vertically with smooth edge fades" },
    StudioOption { value: "aimran_stretchtext", label: "AIMRAN Stretchtext", hint: "Inline dotted-underlined words expand reasoning inside the sentence (no popups)" },
    StudioOption { value: "inline_quote", label: "Left Quote Rail", hint: "Minimal indented reasoning block" },
    StudioOption { value: "minimal_bar", label: "Compact Pill", hint: "Single-line subtle trace pill" },
    StudioOption { value: "hidden", label: "Hidden", hint: "Hide reasoning traces in chat" },
];

pub(crate) const OPT_SCROLLER_STYLE: &[StudioOption] = &[
    StudioOption { value: "beui_rail", label: "BeUI Scroller + Rail", hint: "Auto-follow chat scroller with message preview rail" },
    StudioOption { value: "beui_scroller", label: "BeUI Scroller", hint: "Clean auto-follow chat scroller with slim scrollbar" },
    StudioOption { value: "smooth", label: "Smooth Scroll", hint: "Lenis inertia smooth scrolling container" },
    StudioOption { value: "native", label: "Native Scroll", hint: "Standard browser scroll behavior" },
];

pub(crate) const OPT_STREAMING_STYLE: &[StudioOption] = &[
    StudioOption { value: "beui_stream", label: "BeUI Streaming", hint: "Smooth markdown streaming container with citations" },
    StudioOption { value: "chatcn_streaming_text", label: "ChatCN Streaming Text", hint: "Crisp ChatCN streaming prose paired with animated StreamingCaret cursor" },
    StudioOption { value: "interior_stream", label: "Interior Caret Stream", hint: "Zero-shift token reveal with collapsed inline accent caret & skip/replay" },
    StudioOption { value: "kobra_stream", label: "Kobra Streaming Text", hint: "Smooth token-flow reveal with pulsing accent bar cursor & clean prose" },
    StudioOption { value: "transitions_stream", label: "Transitions.dev Cross-Blur", hint: "Words condense into focus one by one through a subtle cross-blur" },
    StudioOption { value: "easeui_stream", label: "EaseUI Stream", hint: "Minimal EaseUI streaming response with animated settle actions" },
    StudioOption { value: "rareui_stream", label: "RareUI Word Blur", hint: "RareUI word-by-word sharpen stream with gliding accent caret" },
    StudioOption { value: "aui_streaming_text", label: "Word-Stream Accent", hint: "Live word-by-word accent shimmer while generating" },
    StudioOption { value: "editorial", label: "Editorial Minimal", hint: "Quiet borderless prose stream" },
];

pub(crate) const OPT_EMPHASIS_STYLE: &[StudioOption] = &[
    StudioOption { value: "accent", label: "Theme Accent", hint: "Important bold words highlighted in your active theme accent color (Default)" },
    StudioOption { value: "kobra_marker", label: "Kobra Marker", hint: "Architectural highlighter block with hairline accent underline & soft wash" },
    StudioOption { value: "accent_glow", label: "Soft Accent Pill", hint: "Subtle accent-tinted pill around important bold phrases" },
    StudioOption { value: "marker_stroke", label: "Marker Pen Stroke", hint: "Hand-drawn accent highlighter brush under key phrases" },
    StudioOption { value: "neutral_bold", label: "Neutral Bold", hint: "High-contrast monochrome bold text without accent tint" },
];

pub(crate) const OPT_HEADING_STYLE: &[StudioOption] = &[
    StudioOption { value: "accent", label: "Theme Accent", hint: "Markdown headings colored with your active theme accent (Default)" },
    StudioOption { value: "accent_bar", label: "Accent Left Bar", hint: "Crisp 3px accent bar beside display headings" },
    StudioOption { value: "accent_underline", label: "Accent Hairline", hint: "Accent-colored headings with quiet bottom divider line" },
    StudioOption { value: "soft_tint", label: "Soft Accent Tint", hint: "Accent headings over a subtle translucent accent wash" },
    StudioOption { value: "neutral", label: "Neutral Foreground", hint: "Classic monochrome bold display headings" },
];

pub(crate) const OPT_MESSAGE_ACTIONS_STYLE: &[StudioOption] = &[
    StudioOption { value: "aui_message_actions", label: "Assistant Actions", hint: "Copy, retry & steps action strip (Default)" },
    StudioOption { value: "beui_inline", label: "BeUI Inline", hint: "Integrated BeUI streaming copy & retry bar" },
    StudioOption { value: "minimal", label: "Minimal Copy", hint: "Quiet copy, retry & metadata strip" },
];

pub(crate) const OPT_CITATIONS_STYLE: &[StudioOption] = &[
    StudioOption { value: "beui_citations", label: "BeUI Sources Drawer", hint: "Compact source badges & expandable drawer (Default)" },
    StudioOption { value: "chatcn_source_document", label: "ChatCN Source & Doc Viewer", hint: "Grounded SourceDocument chips expanding into an inline DocumentViewer reader" },
    StudioOption { value: "uistacks_citation_row", label: "UIStacks Citation Row", hint: "Stacked favicon discs & source count expanding into linked cards with Show all" },
    StudioOption { value: "kokonut_citations", label: "KokonutUI Citations", hint: "Stacked site monograms & animated source list with hover highlights" },
    StudioOption { value: "minimal_pills", label: "Minimal Pills", hint: "Quiet inline link chips with host domains" },
];

pub(crate) const OPT_APPROVAL_STYLE: &[StudioOption] = &[
    StudioOption { value: "aui_permission_grant", label: "Permission Grant", hint: "Clean capability reach & Deny/Session/Always receipt (Default)" },
    StudioOption { value: "uistacks_approval_request", label: "UIStacks Approval Request", hint: "Risk pill, structured key-value details, drawn SVG check/cross & in-place resolution" },
    StudioOption { value: "kokonut_approval", label: "KokonutUI Hold-to-Allow", hint: "Structured card with animated Don't-ask-again check & Hold-to-Allow for destructive calls" },
    StudioOption { value: "beui_approval", label: "BeUI Approval Card", hint: "Structured parameter disclosure with Allow/Always/Deny" },
    StudioOption { value: "easeui_approval", label: "EaseUI Tool Approval", hint: "Compact spring-collapsing EaseUI approval card" },
    StudioOption { value: "compact_card", label: "Compact Card", hint: "Classic inline approval strip" },
];

pub(crate) const OPT_ACTIVITY_STYLE: &[StudioOption] = &[
    StudioOption { value: "aui_tool_call_icon", label: "Collapsible+", hint: "Default: Collapsible tool rows with semantic icons from your active icon family" },
    StudioOption { value: "chatcn_tool_call", label: "ChatCN Tool Cards", hint: "Smart specialized ChatCN cards for WebFetch, FileRead, SearchCode, CodeExec & Fallback" },
    StudioOption { value: "chatcn_run_status", label: "ChatCN Run Status", hint: "Compact lifecycle RunStatus bar with step counts, elapsed timer & collapsible tool trace" },
    StudioOption { value: "kokonut_tool_calls", label: "KokonutUI Tool Calls", hint: "Overlapping icon stack, folding tool rail & live step durations" },
    StudioOption { value: "aui_tool_call", label: "Collapsible ToolCall", hint: "Minimal assistant-ui expandable chevron request/result rows" },
    StudioOption { value: "aui_smart", label: "Smart Elements", hint: "Auto-dispatches Terminal, CodeRunner, Diff, FileTree, WebSearch & ToolError" },
    StudioOption { value: "easeui_tool_chip", label: "EaseUI Tool Chips", hint: "Compact EaseUI pill chips with crossfading status indicators" },
    StudioOption { value: "beui_tool_result", label: "BeUI Tool Result", hint: "Collapsible live log cards with syntax highlight & copy" },
    StudioOption { value: "beui_activity", label: "BeUI Activity Feed", hint: "Grouped activity feed with thinking shimmer & gliding tool rows" },
    StudioOption { value: "aui_run_activity", label: "Run Activity", hint: "Collapsible run commentary & tool activity rail" },
    StudioOption { value: "aui_tool_timeline", label: "Tool Timeline", hint: "Step-by-step verb chips with diff file stats" },
    StudioOption { value: "aui_terminal_block", label: "Terminal Block", hint: "ANSI-aware terminal command block with copy" },
    StudioOption { value: "aui_code_runner", label: "Code Runner", hint: "Dedicated code & output execution surface" },
    StudioOption { value: "detailed_card", label: "Detailed Cards", hint: "Expanded output cards with latency & diff" },
    StudioOption { value: "terminal_line", label: "Hono Log Line", hint: "Compact monospace `--> tool ok 4ms` rows" },
    StudioOption { value: "minimal_pills", label: "Minimal Pills", hint: "Single-line inline tool status chips" },
    StudioOption { value: "hidden", label: "Hidden", hint: "Hide intermediate activity & tool execution rows" },
];

pub(crate) const OPT_TOOLTIP_STYLE: &[StudioOption] = &[
    StudioOption { value: "accent_edge", label: "Accent Edge", hint: "Dark card with subtle accent hairline edge (Default)" },
    StudioOption { value: "shadcn_tooltip", label: "shadcn Tooltip", hint: "Clean New-York high-contrast shadcn tooltip pill with crisp focus legibility" },
    StudioOption { value: "chatcn_tooltip", label: "ChatCN Tooltip", hint: "Quiet ChatCN dark surface tooltip with hairline shadow ring & shortcut keycap" },
    StudioOption { value: "kobra_hover_card", label: "Kobra Hover Card", hint: "Elevated Kobra inspection card with crisp accent rail & shortcut keycap" },
    StudioOption { value: "skiper101_arrow", label: "Skiper101 Arrow Tooltip", hint: "Crisp outlined tooltip with directional bordered pointer arrow" },
    StudioOption { value: "skiper43_vercel", label: "Skiper43 Vercel Tooltip", hint: "Precision clip-path inverted Vercel tooltip with shortcut keycap" },
    StudioOption { value: "skecher_gooey", label: "SkecherUI Gooey Tooltip", hint: "Liquid SVG metaball droplet detaching with tactile spring physics" },
    StudioOption { value: "minimal_glass", label: "Frosted Glass", hint: "Translucent blurred glass hover badge" },
    StudioOption { value: "solid_contrast", label: "High Contrast", hint: "Inverted foreground pill for instant legibility" },
    StudioOption { value: "accent_solid", label: "Solid Accent", hint: "Filled primary accent badge with crisp contrast" },
    StudioOption { value: "quiet_matte", label: "Quiet Matte", hint: "Subtle neutral matte surface with hairline border" },
];

pub(crate) const OPT_TOOLTIP_SHAPE: &[StudioOption] = &[
    StudioOption { value: "pill", label: "Capsule Pill", hint: "Full rounded-full pill silhouette (Default)" },
    StudioOption { value: "rounded", label: "Soft Rounded", hint: "Compact 8px rounded rectangle" },
    StudioOption { value: "sharp", label: "Crisp Sharp", hint: "Architectural 4px corner radius" },
];

pub(crate) const OPT_TOOLTIP_MOTION: &[StudioOption] = &[
    StudioOption { value: "spring", label: "Spring Glide", hint: "Tactile directional slide & scale pop (Default)" },
    StudioOption { value: "fade", label: "Quiet Fade", hint: "Pure opacity reveal with zero shift" },
    StudioOption { value: "instant", label: "Instant", hint: "Zero animation latency on hover" },
];

pub(crate) const OPT_DASHBOARD_LAYOUT: &[StudioOption] = &[
    StudioOption { value: "bento_grid", label: "Bento Grid", hint: "Balanced multi-column visual analytics layout (Default)" },
    StudioOption { value: "editorial_stack", label: "Editorial Stack", hint: "Full-width stacked narrative cards & charts" },
    StudioOption { value: "compact_ops", label: "Compact Ops", hint: "High-density telemetry & logs operations grid" },
];

pub(crate) const OPT_DASHBOARD_WIDGET_KIT: &[StudioOption] = &[
    StudioOption { value: "echarts", label: "Apache ECharts", hint: "High-density interactive ECharts heatmaps & series (Default)" },
    StudioOption { value: "motion_brew", label: "Motion-Brew Kit", hint: "RecapCard, ActivityGrid, MixChart, QuotaGauge & UsageRing" },
    StudioOption { value: "hybrid", label: "Hybrid Studio", hint: "Combines Motion-Brew recap & gauges with ECharts analytics" },
];

pub(crate) const OPT_DASHBOARD_RECAP_STYLE: &[StudioOption] = &[
    StudioOption { value: "motion_brew_recap", label: "Motion-Brew RecapCard", hint: "Animated telemetry narrative with milestone badges (Default)" },
    StudioOption { value: "aimran_marker_highlight", label: "AIMRAN Marker Highlight", hint: "Hand-drawn staggered marker pen strokes with Replay button" },
    StudioOption { value: "aimran_stretchtext", label: "AIMRAN Stretchtext", hint: "Tap underlined metrics to expand telemetry details inline" },
];

pub(crate) const OPT_DASHBOARD_CHART_THEME: &[StudioOption] = &[
    StudioOption { value: "monochrome_accent", label: "Monochrome Accent", hint: "Strict 60/30/10 monochrome + single theme accent ramp (Default)" },
    StudioOption { value: "soft_gradient", label: "Soft Gradient", hint: "Luminous area fills & smooth tonal transitions" },
    StudioOption { value: "crisp_outline", label: "Crisp Outline", hint: "Minimal hairline strokes with transparent fills" },
];

pub(crate) const OPT_DASHBOARD_HEATMAP_SHAPE: &[StudioOption] = &[
    StudioOption { value: "rounded", label: "Rounded Squares", hint: "Classic GitHub-style soft rounded cells (Default)" },
    StudioOption { value: "square", label: "Sharp Pixels", hint: "Crisp 0px architectural matrix tiles" },
    StudioOption { value: "circle", label: "Dot Matrix", hint: "Circular activity dots across calendar weeks" },
];

pub(crate) const OPT_DASHBOARD_HEATMAP_RANGE: &[StudioOption] = &[
    StudioOption { value: "year", label: "Full Year (52w)", hint: "365-day contribution calendar (Default)" },
    StudioOption { value: "half_year", label: "6 Months (26w)", hint: "Compact half-year activity heatmap" },
    StudioOption { value: "quarter", label: "90 Days (13w)", hint: "Focused quarterly usage view" },
];

pub(crate) const OPT_LOADING_STYLE: &[StudioOption] = &[
    StudioOption { value: "beui_loader", label: "BeUI Motion Loader", hint: "Animated motion glyph + shimmer status" },
    StudioOption { value: "chatcn_thinking_indicator", label: "ChatCN Thinking Indicator", hint: "Minimal ChatCN pulsing shimmer indicator with live elapsed clock" },
    StudioOption { value: "uistacks_thinking_state", label: "UIStacks Thinking State", hint: "Editorial pulsing phase pill with smooth vertical crossfade & live clock" },
    StudioOption { value: "uistacks_typing_indicator", label: "UIStacks Typing Indicator", hint: "Tactile three-dot wave capsule with spring bounce & active status label" },
    StudioOption { value: "uistacks_generation_progress", label: "UIStacks Generation Progress", hint: "Staged rail with breathing dot, shimmer bar, rolling % & elapsed clock" },
    StudioOption { value: "beui_pro_thinking", label: "BeUI Pro Thinking Loader", hint: "Orbital accent ring + animated phase readout + live mono timer" },
    StudioOption { value: "transitions_thinking", label: "Transitions.dev Thinking States", hint: "Shimmering status line swapping states vertically through subtle blur" },
    StudioOption { value: "transitions_matrix", label: "Transitions.dev 4×4 Matrix", hint: "Precision 4×4 2px dot matrix loader with scan/orbit pulse + shimmer" },
    StudioOption { value: "kokonut_loading", label: "KokonutUI Step Rail", hint: "Animated filling step rail with wave letters & scrolling step log" },
    StudioOption { value: "easeui_pixel_loader", label: "EaseUI Pixel Loader", hint: "Independent randomized 3×3 twinkling pixel grid + timer" },
    StudioOption { value: "rareui_ai_status", label: "RareUI AI Status", hint: "Spring-morphing RareUI icon & shimmer status indicator" },
    StudioOption { value: "aui_thinking_indicator", label: "Thinking Indicator", hint: "Minimal pulsing accent dot + shimmer + live timer" },
    StudioOption { value: "aui_loading_dots", label: "3×3 Matrix Dots", hint: "Assistant-UI 3×3 dot matrix wave loader" },
    StudioOption { value: "aui_loading_squares", label: "3×3 Matrix Squares", hint: "Crisp pixel-square 3×3 wave loader" },
    StudioOption { value: "aui_loading_rounded", label: "3×3 Matrix Rounded", hint: "Soft rounded 3×3 tile wave loader" },
];

pub(crate) const OPT_DIFF_STYLE: &[StudioOption] = &[
    StudioOption { value: "aui_code_diff", label: "Code Diff", hint: "Animated unified diff with +/− gutter & stats (Default)" },
    StudioOption { value: "beui_pro_diff", label: "BeUI Pro Diff Review Files", hint: "Multi-file collapsible diff reviewer with viewed checkmarks & +/- meters" },
    StudioOption { value: "kokonut_diff", label: "KokonutUI Diff Review", hint: "Multi-file reviewable diff with 5-block bar, Accept/Reject & Undo" },
    StudioOption { value: "aui_reviewable_diff", label: "Reviewable Diff", hint: "Interactive per-hunk Keep / Discard diff review" },
    StudioOption { value: "minimal_inline", label: "Minimal Inline", hint: "Plain monospace diff lines without header" },
];

pub(crate) const OPT_SHELL_STYLE: &[StudioOption] = &[
    StudioOption { value: "aui_terminal_block", label: "Terminal Block", hint: "ANSI color terminal with exit code & copy (Default)" },
    StudioOption { value: "chatcn_terminal", label: "ChatCN Terminal", hint: "ChatCN shell frame with ANSI SGR output parser, cwd badge & exit status" },
    StudioOption { value: "aimran_copy_cmd", label: "AIMRAN Copy Command", hint: "Sweep highlight command bar with self-drawing SVG checkmark" },
    StudioOption { value: "aui_code_runner", label: "Code Runner", hint: "Structured command + output runner card" },
    StudioOption { value: "minimal_mono", label: "Minimal Output", hint: "Borderless quiet monospace block" },
];

pub(crate) const OPT_CODE_BLOCK_STYLE: &[StudioOption] = &[
    StudioOption { value: "aui_code_runner", label: "Code Runner", hint: "Clean code runner surface with language & copy (Default)" },
    StudioOption { value: "chatcn_code_block", label: "ChatCN Code Block", hint: "ChatCN code frame with language tag, line-number toggle, wrap & copy" },
    StudioOption { value: "chatcn_snippet", label: "ChatCN Snippet", hint: "Compact ChatCN single-bar snippet card for CLI commands & short code" },
    StudioOption { value: "kobra_code", label: "Kobra Code Block", hint: "Minimal dark/light Kobra code frame with language tag, line gutter & copy" },
    StudioOption { value: "easeui_code", label: "EaseUI Code Block", hint: "Zero-overhead EaseUI figure with syntax tokens & copy button" },
    StudioOption { value: "rareui_code", label: "RareUI Prism Code", hint: "Accent-tinted Prism syntax highlighting with animated copy" },
    StudioOption { value: "aimran_copy_cmd", label: "AIMRAN Copy Command", hint: "Compact sweep-highlight copy pill for single-line CLI snippets" },
    StudioOption { value: "minimal_code", label: "Borderless Minimal", hint: "Ultra-clean subtle top-divider code block" },
    StudioOption { value: "bordered_code", label: "Classic Bordered", hint: "Framed code block with header bar" },
];

pub(crate) const OPT_TASK_LIST_STYLE: &[StudioOption] = &[
    StudioOption { value: "aui_todo_list", label: "Assistant-UI Todo List", hint: "Structured live-synced SQLite Task DAG checklist (Default)" },
    StudioOption { value: "chatcn_plan", label: "ChatCN Plan", hint: "Collapsible ChatCN execution plan card with progress rail & phase steps" },
    StudioOption { value: "chatcn_todo_list", label: "ChatCN Todo List", hint: "Clean ChatCN interactive checklist with live done/active/pending counters" },
    StudioOption { value: "chatcn_task", label: "ChatCN Task Cards", hint: "Individual ChatCN task cards with status badge, step index & verification note" },
    StudioOption { value: "uistacks_plan_card", label: "UIStacks Plan Card", hint: "Collapsible milestone plan card with progress meter, step badges & status chips" },
    StudioOption { value: "uistacks_checks_list", label: "UIStacks Checks List", hint: "Verification checklist with drawn SVG pass/fail marks & live running spinner" },
    StudioOption { value: "interior_task_steps", label: "Interior TaskSteps", hint: "Zero-shift pre-mounted step list with active shimmer & spring pop checks" },
    StudioOption { value: "dissolve_task_check", label: "Dissolve TaskCheck", hint: "Spring checkbox fill, 220ms SVG check draw, line strike & dust-dissolve feel" },
    StudioOption { value: "kobra_task_list", label: "Kobra Task List", hint: "Architectural numbered task list with live completion progress bar" },
    StudioOption { value: "kobra_plan_card", label: "Kobra Plan Card", hint: "Elevated Kobra plan header card with dependency badges & step verification" },
];

pub(crate) const OPT_QUESTION_STYLE: &[StudioOption] = &[
    StudioOption { value: "minimal_hairline", label: "Minimal Hairline", hint: "Borderless hairline-divided choices & streamlined forms" },
    StudioOption { value: "minimal_rail", label: "Minimal Accent Rail", hint: "Quiet left accent rail with zero outer card chrome" },
    StudioOption { value: "minimal_sheet", label: "Minimal Swiss Sheet", hint: "Flat 1px framed sheet with clean row dividers and docked footer" },
    StudioOption { value: "minimal_pills", label: "Minimal Chip Select", hint: "Ultra-compact wrapping choice chips and streamlined form rows" },
    StudioOption { value: "minimal_terminal", label: "Minimal Monospace", hint: "Developer-native CLI prompt with monospace markers" },
    StudioOption { value: "aui_question_flow", label: "Assistant-UI Prompt", hint: "Clean inline option list, recommendation & guided flow (Default)" },
    StudioOption { value: "chatcn_questionnaire", label: "ChatCN Questionnaire", hint: "Structured ChatCN multi-step questionnaire with crisp option cards & progress" },
    StudioOption { value: "uistacks_clarifying_question", label: "UIStacks Clarifying Question", hint: "Tactile numbered option cards with keyboard selection, custom reply & spring settle" },
    StudioOption { value: "beui_pro_questionnaire", label: "BeUI Pro Questionnaire", hint: "Numbered interactive questionnaire card with 1-9 keycaps & progress meter" },
    StudioOption { value: "kobra_question_card", label: "Kobra Question Card", hint: "Structured Kobra decision card with A/B/C lettered tiles & recommended tag" },
];

pub(crate) const OPT_RESTORE_POINTS_STYLE: &[StudioOption] = &[
    StudioOption { value: "uistacks_restore_points", label: "UIStacks Restore Points", hint: "Timeline checkpoint list with file diff summary, scope selector & one-click Rewind (Default)" },
    StudioOption { value: "chatcn_checkpoint", label: "ChatCN Checkpoint", hint: "Inline ChatCN checkpoint cards with turn anchor, changed-file pill & instant restore" },
    StudioOption { value: "classic_popover", label: "Classic Checkpoint Popover", hint: "Original compact checkpoint popover menu with expandable diffs" },
    StudioOption { value: "compact_list", label: "Compact Monospace List", hint: "Minimal dense checkpoint rows for fast keyboard scanning" },
];

pub(crate) const OPT_ERROR_STATE_STYLE: &[StudioOption] = &[
    StudioOption { value: "aui_error_card", label: "Assistant-UI Error Card", hint: "Soft destructive tinted card with icon & pill Retry button (Default)" },
    StudioOption { value: "chatcn_notice_cards", label: "ChatCN Rate-Limit & Safety Notices", hint: "Auto-dispatches ChatCN RateLimitBanner (429), SafetyNotice (policy) & SystemNotice" },
    StudioOption { value: "easeui_alert", label: "EaseUI Stripe Alert", hint: "High-contrast neutral surface with destructive left stripe & Retry action" },
    StudioOption { value: "beui_alert", label: "BeUI Motion Alert", hint: "Animated spring error alert with structured message & Retry action" },
    StudioOption { value: "compact_bar", label: "Compact Strip", hint: "Single-row low-profile error strip with inline Retry" },
    StudioOption { value: "minimal_text", label: "Minimal Inline", hint: "Borderless quiet error notice with accent Retry link" },
];

pub(crate) const OPT_STOPPED_RUN_STYLE: &[StudioOption] = &[
    StudioOption { value: "aui_stopped_run", label: "Assistant-UI Stopped Run", hint: "Partial response cursor, stopped pill & Continue / Discard actions (Default)" },
    StudioOption { value: "compact_banner", label: "Compact Banner", hint: "Single-row muted banner bar with stop icon & Continue / Discard buttons" },
    StudioOption { value: "accent_rail", label: "Accent Left Rail", hint: "Left-bordered partial trace with inline Continue / Discard controls" },
    StudioOption { value: "minimal_notice", label: "Minimal Notice", hint: "Borderless understated stopped label with quiet inline actions" },
];

pub(crate) const OPT_FILE_TREE_STYLE: &[StudioOption] = &[
    StudioOption { value: "aui_file_tree", label: "Assistant-UI File Tree", hint: "Indented folder/file hierarchy card with +/− diff totals (Default)" },
    StudioOption { value: "compact_list", label: "Compact Path List", hint: "Dense monospace file path list with inline +/− badges" },
    StudioOption { value: "minimal_flat", label: "Minimal Flat", hint: "Borderless left-rail file tree with zero outer card chrome" },
    StudioOption { value: "bordered_panel", label: "Framed Explorer", hint: "Structured explorer header bar with full hairline panel border" },
];

pub(crate) const OPT_WEB_SEARCH_STYLE: &[StudioOption] = &[
    StudioOption { value: "aui_web_search", label: "Assistant-UI Search", hint: "Compact query pill & collapsible source domain list (Default)" },
    StudioOption { value: "chatcn_web_fetch", label: "ChatCN Tool Web Fetch", hint: "ChatCN structured web-fetch & search card with URL domain chips & snippet preview" },
    StudioOption { value: "uistacks_web_search_progress", label: "UIStacks Web Search Progress", hint: "Staged query -> scanning -> synthesizing rail with stacked domain favicons" },
    StudioOption { value: "rareui_web_search", label: "RareUI Web Search", hint: "Animated globe progress ring, favicon stack & expandable source cards" },
    StudioOption { value: "compact_cards", label: "Compact Source Cards", hint: "Clean 2-column source cards with host domain badges" },
    StudioOption { value: "minimal_links", label: "Minimal Link List", hint: "Borderless quiet search query header with clean source links" },
];

pub(crate) const OPT_ELEMENT_CHROME: &[StudioOption] = &[
    StudioOption { value: "borderless", label: "Borderless", hint: "Zero outer card borders — ultra-clean editorial surfaces" },
    StudioOption { value: "minimal", label: "Minimal Hairline", hint: "Quiet top/bottom dividers with zero heavy chrome (Default)" },
    StudioOption { value: "bordered", label: "Framed Border", hint: "Full 1px crisp hairline border on element cards" },
];

pub(crate) const OPT_TABLE_STYLE: &[StudioOption] = &[
    StudioOption { value: "borderless", label: "Borderless", hint: "Zero borders, airy spacing & hover highlight (Default)" },
    StudioOption { value: "chatcn_table", label: "ChatCN Table", hint: "ChatCN sortable data table with quick filter, row count & one-click CSV copy" },
    StudioOption { value: "uistacks_streaming_table", label: "UIStacks Streaming Table", hint: "Staggered row reveal table with sticky header, row count & quick filter" },
    StudioOption { value: "minimal", label: "Minimal Hairlines", hint: "Quiet header divider only, no outer box" },
    StudioOption { value: "striped", label: "Soft Striped", hint: "Alternating subtle surface rows, borderless edges" },
    StudioOption { value: "bordered", label: "Framed Table", hint: "Full card frame with row rules" },
    StudioOption { value: "easeui_table", label: "EaseUI Resizable Table", hint: "EaseUI table with hover sort arrows & drag-resizable columns" },
];

pub(crate) const OPT_LOADER_VARIANT: &[StudioOption] = &[
    StudioOption { value: "transitions_matrix_scan", label: "Matrix Dot — Scan (Transitions.dev)", hint: "4×4 micro-dot matrix sweeping cleanly across columns" },
    StudioOption { value: "transitions_matrix_twinkle", label: "Matrix Dot — Twinkle (Transitions.dev)", hint: "4×4 micro-dot matrix with organic shimmer twinkle" },
    StudioOption { value: "transitions_matrix_orbit", label: "Matrix Dot — Orbit (Transitions.dev)", hint: "4×4 micro-dot perimeter orbit around a steady core" },
    StudioOption { value: "transitions_matrix_pulse", label: "Matrix Dot — Pulse (Transitions.dev)", hint: "4×4 micro-dot radial center-out pulse" },
    StudioOption { value: "aicss_orb", label: "AICSS Plasma Orb", hint: "aicss.dev pure-CSS swirling plasma orb tuned for inline and card loaders" },
    StudioOption { value: "easeui_pixel_loader", label: "EaseUI Pixel Loader", hint: "EaseUI crisp pixel-grid loading matrix with subtle pulse" },
    StudioOption { value: "libraries_thinking_orb", label: "Libraries.dev Thinking Orb", hint: "9-state animated kinetic orb tuned for inline and avatar scales" },
    StudioOption { value: "halaska_orb", label: "Halaska Orbit Orb", hint: "Concentric orbital SVG ring with satellite node" },
    StudioOption { value: "dot-matrix", label: "Dot Matrix", hint: "3×3 diagonal shimmering wave" },
    StudioOption { value: "dots", label: "Bouncing Dots", hint: "Classic rhythmic 3-dot pulse" },
    StudioOption { value: "bars", label: "Equalizer Bars", hint: "Vertical pulsing signal bars" },
    StudioOption { value: "spinner", label: "Arc Spinner", hint: "Minimal precision ring spinner" },
    StudioOption { value: "comet", label: "Comet Orbit", hint: "Orbital fading particle trail" },
    StudioOption { value: "morph", label: "Polygon Morph", hint: "Morphing geometric polygon loop" },
    StudioOption { value: "metaballs", label: "Liquid Metaballs", hint: "Gooey merging dual orbs" },
    StudioOption { value: "newton", label: "Newton Cradle", hint: "Kinetic momentum spheres" },
    StudioOption { value: "helix", label: "DNA Helix", hint: "Intertwining double-helix wave" },
    StudioOption { value: "dither", label: "Bayer Dither", hint: "4×4 halftone threshold shimmer" },
    StudioOption { value: "ascii-braille", label: "CLI Braille", hint: "Native terminal braille spinner" },
    StudioOption { value: "scramble", label: "Text Scramble", hint: "Monospace glyph decode loop" },
];

pub(crate) const OPT_THEME_TRANSITION: &[StudioOption] = &[
    StudioOption { value: "circle-blur", label: "Circle + Blur (Skiper26)", hint: "Radial circular reveal with soft blur sweep (Default)" },
    StudioOption { value: "greatui_blur_fade", label: "Great-UI Blur Fade", hint: "great-ui.com cross-blur optical fade via Web View Transition API" },
    StudioOption { value: "greatui_circular_reveal", label: "Great-UI Circular Reveal", hint: "great-ui.com expanding circular clip-path reveal centered at click coordinates" },
    StudioOption { value: "greatui_swipe", label: "Great-UI Swipe Curtain", hint: "great-ui.com angled directional swipe curtain reveal across the viewport" },
    StudioOption { value: "circle", label: "Crisp Circle (Skiper26)", hint: "Sharp circular radial reveal from toggle origin" },
    StudioOption { value: "skiper26_bottom_up", label: "Skiper26 Bottom-Up", hint: "Smooth upward clip-path reveal sweeping from bottom edge" },
    StudioOption { value: "skiper26_top_down", label: "Skiper26 Top-Down", hint: "Crisp downward curtain reveal from top edge" },
    StudioOption { value: "skiper26_diagonal", label: "Skiper26 Diagonal Sweep", hint: "Angled polygon curtain sweep across the viewport" },
    StudioOption { value: "rectangle", label: "Wipe Sweep", hint: "Directional rectangular curtain reveal" },
    StudioOption { value: "blinds", label: "Shutter Blinds", hint: "Tiled vertical louver reveal" },
];

pub(crate) const OPT_THEME_TOGGLE_ICON: &[StudioOption] = &[
    StudioOption { value: "default", label: "Classic Sun / Moon", hint: "Standard crisp Sun / Moon icon swap (Default)" },
    StudioOption { value: "knowns_theme_toggle", label: "Knowns-UI Theme Toggle", hint: "Tactile sliding capsule switch with spring celestial thumb" },
    StudioOption { value: "skiper4_eclipse", label: "Skiper4 Eclipse Morph", hint: "Animated SVG circular mask morphing into crescent moon" },
    StudioOption { value: "skiper4_rays", label: "Skiper4 Sun Rays", hint: "Spring-rotating solar core with expanding/collapsing rays" },
    StudioOption { value: "skiper4_horizon", label: "Skiper4 Horizon Split", hint: "180° geometric half-moon/sun disc flip" },
    StudioOption { value: "skiper4_classic_fill", label: "Skiper4 Expand Fill", hint: "Rising circular dark/light fill mask transition" },
    StudioOption { value: "skiper4_minimal_dot", label: "Skiper4 Minimal Orbit", hint: "Accent orbiting dot sliding inside precision ring" },
];

pub(crate) const OPT_SCROLLBAR_STYLE: &[StudioOption] = &[
    StudioOption { value: "accent_thin", label: "Slim Accent", hint: "Crisp slim vertical scrollbar tinted with active color" },
    StudioOption { value: "muted_thin", label: "Slim Neutral", hint: "Quiet neutral hairline vertical scrollbar" },
    StudioOption { value: "minimal", label: "Ultra-Thin Ghost", hint: "Subtle low-opacity scrollbar brightening smoothly on hover/scroll" },
    StudioOption { value: "beui_message_scroller", label: "BeUI Message Scroller", hint: "@beui/message-scroller floating capsule rail track with kinetic spring thumb & hover glow" },
];

pub(crate) const OPT_CHAT_SCROLLBAR_SIDE: &[StudioOption] = &[
    StudioOption { value: "right", label: "Right Side", hint: "Standard right-edge vertical scrollbar along the chat stream (Default)" },
    StudioOption { value: "left", label: "Left Side", hint: "Left-edge vertical scrollbar positioned cleanly along the left chat margin" },
];

pub(crate) const OPT_SCROLLBAR_COLOR: &[StudioOption] = &[
    StudioOption { value: "theme_accent", label: "Theme Accent", hint: "Uses the active global theme accent color (Default)" },
    StudioOption { value: "muted_neutral", label: "Muted Neutral", hint: "Subtle theme muted text tone" },
    StudioOption { value: "foreground", label: "Foreground", hint: "High-contrast primary foreground tone" },
    StudioOption { value: "border_strong", label: "Border Strong", hint: "Architectural hairline border tone" },
    StudioOption { value: "custom", label: "Custom Hex", hint: "Pick any custom hex tint for global vertical scrollbars" },
];

pub(crate) const OPT_SCROLL_INDICATOR: &[StudioOption] = &[
    StudioOption { value: "none", label: "Clean / None", hint: "No overlay fade or scroll meter (Default)" },
    StudioOption { value: "heroui_scroll_shadow", label: "HeroUI ScrollShadow", hint: "HeroUI v3 automatic overflow-aware edge fade shadows along scroll boundaries" },
    StudioOption { value: "beui_smooth_scroll", label: "BeUI Smooth Scroll", hint: "BeUI Lenis-powered smooth inertia scroll container" },
    StudioOption { value: "beui_scroll_reveal", label: "BeUI Scroll Reveal", hint: "BeUI blur-and-lift viewport entrance animation on scroll" },
    StudioOption { value: "skiper41_progressive_blur", label: "Skiper41 Progressive Blur", hint: "Layered optical backdrop-blur edge masks fading scroll boundaries smoothly" },
    StudioOption { value: "skiper87_fade", label: "Skiper87 Scroll Fade", hint: "Soft top & bottom boundary fade masks while scrolling" },
    StudioOption { value: "skiper89_bar", label: "Skiper89 Progress Bar 001", hint: "Accent top scroll progress bar with live percentage pill" },
    StudioOption { value: "skiper94_ring", label: "Skiper94 Progress Ring 002", hint: "Floating circular SVG scroll progress ring & percent readout" },
    StudioOption { value: "skiper87_and_89", label: "Skiper87 Fade + 89 Bar", hint: "Combines smooth top/bottom edge fade with top progress bar" },
];

pub(crate) const OPT_INPUT_CARET_STYLE: &[StudioOption] = &[
    StudioOption { value: "skiper106_smooth", label: "Smooth Accent Beam", hint: "Spring-gliding 2px glowing vertical accent caret (Default)" },
    StudioOption { value: "chatcn_streaming_caret", label: "ChatCN Streaming Caret", hint: "ChatCN crisp pulsing accent caret bar matching live generation streams" },
    StudioOption { value: "glow_beam", label: "Luminous Halo Beam", hint: "Spring-gliding beam with soft radiant accent halo glow" },
    StudioOption { value: "terminal_block", label: "Terminal Solid Block", hint: "Classic retro translucent block cursor spanning the active cell" },
    StudioOption { value: "hollow_block", label: "Hollow Frame Block", hint: "Architectural 1.5px accent outline box cursor" },
    StudioOption { value: "underline_bar", label: "Underline Bar", hint: "Sleek bottom accent underscore (_) gliding beneath the text" },
    StudioOption { value: "thick_pillar", label: "Bold Accent Pillar", hint: "Rounded 3.5px capsule cursor with crisp spring glide" },
    StudioOption { value: "native_accent", label: "Native Accent Caret", hint: "Standard OS blinking caret tinted with active theme accent" },
    StudioOption { value: "native_default", label: "System Default", hint: "Native browser text cursor with zero overlay" },
];

pub(crate) const OPT_COMPOSER_BORDER_ANIM: &[StudioOption] = &[
    StudioOption { value: "border_beam_md", label: "Border Beam Glow", hint: "Libraries.dev BorderBeam (md) — luminous beam orbiting the composer (Default)" },
    StudioOption { value: "border_beam_sm", label: "Border Beam Compact", hint: "Libraries.dev BorderBeam (sm) — tighter compact light runner" },
    StudioOption { value: "border_beam_line", label: "Border Beam Line", hint: "Libraries.dev BorderBeam (line) — crisp traveling light bar along bottom edge" },
    StudioOption { value: "border_beam_pulse_out", label: "Border Beam Pulse Out", hint: "Libraries.dev BorderBeam (pulse-outside) — outward breathing bloom aura" },
    StudioOption { value: "border_beam_pulse_in", label: "Border Beam Pulse In", hint: "Libraries.dev BorderBeam (pulse-inner) — contained soft inner breathe" },
    StudioOption { value: "accent_orbit", label: "Accent Comet Orbit", hint: "Strict 60/30/10 single-accent comet gliding cleanly around composer rim" },
    StudioOption { value: "accent_shimmer_edge", label: "Accent Edge Shimmer", hint: "Subtle traveling theme-accent highlight sweeping across top & bottom borders" },
    StudioOption { value: "accent_breathe_halo", label: "Accent Breathe Halo", hint: "Calm rhythmic ambient halo pulsing while Zenko executes tasks" },
    StudioOption { value: "none", label: "Off / Static", hint: "Disable animated composer border effects" },
];

pub(crate) const OPT_COMPOSER_ANIM_TRIGGER: &[StudioOption] = &[
    StudioOption { value: "while_working", label: "While Agent Works", hint: "Activates smoothly when Zenko is thinking, streaming, or running tasks (Default)" },
    StudioOption { value: "always", label: "Always Active", hint: "Continuously animates around the chat input box" },
    StudioOption { value: "on_focus", label: "On Focus & Working", hint: "Lights up when typing in the input or while Zenko executes tasks" },
    StudioOption { value: "off", label: "Disabled", hint: "Keep the composer border completely static" },
];

pub(crate) const OPT_TABS_VARIANT: &[StudioOption] = &[
    StudioOption { value: "pill", label: "Spring Pill", hint: "Gliding pill indicator with inverted clip label" },
    StudioOption { value: "beui_tabs", label: "BeUI Tabs", hint: "BeUI animated sliding indicator tabs with spring transitions" },
    StudioOption { value: "beui_expandable_tabs", label: "BeUI Expandable Tabs", hint: "BeUI compact icon tabs that expand smoothly to reveal labels & panels" },
    StudioOption { value: "segment", label: "Segmented", hint: "Compact rounded segmented control bar" },
    StudioOption { value: "underline", label: "Underline", hint: "Minimal hairline accent underline tabs" },
    StudioOption { value: "skiper96", label: "Skiper96 Expandable", hint: "Spring-expanding icon + label tabs inspired by Skiper UI 96" },
];

pub(crate) const OPT_ACCORDION_STYLE: &[StudioOption] = &[
    StudioOption { value: "bouncy", label: "Bouncy Accordion", hint: "Spring-grouped BeUI cards that part on expand" },
    StudioOption { value: "compact", label: "Compact Tree", hint: "Tight indented disclosure rows" },
    StudioOption { value: "rareui_faq", label: "RareUI Chat FAQ", hint: "Conversational Q&A spring bubbles with Zenko avatar" },
];

pub(crate) const OPT_ALERT_STYLE: &[StudioOption] = &[
    StudioOption { value: "beui_alert", label: "BeUI Animated Alert", hint: "Spring-entering semantic alerts with dismiss" },
    StudioOption { value: "kryptonite_alert", label: "Kryptonite Alert", hint: "Crystalline rim-lit alert with specular top edge & soft radial glow" },
    StudioOption { value: "knowns_alert", label: "Knowns-UI Alert", hint: "Architectural left-accented alert with icon badge, structured body & dismiss" },
    StudioOption { value: "chatcn_system_notice", label: "ChatCN System Notice", hint: "Clean ChatCN inline system notice bar with icon badge & quick action" },
    StudioOption { value: "easeui_alert", label: "EaseUI Stripe Alert", hint: "Accent-striped EaseUI alert with high-contrast neutral body" },
    StudioOption { value: "compact", label: "Compact Strip", hint: "Quiet single-line status strips" },
];

pub(crate) const OPT_COMMAND_PALETTE_STYLE: &[StudioOption] = &[
    StudioOption { value: "default", label: "Zenko Center Morph", hint: "Unfolding CenterMorph command dialog (Default)" },
    StudioOption { value: "easeui_palette", label: "EaseUI Command Palette", hint: "Native dialog command palette with grouped keyboard search" },
];

pub(crate) const OPT_TOAST_STYLE: &[StudioOption] = &[
    StudioOption { value: "default", label: "Zenko Alert Card", hint: "Clean theme-aware toast card with subtle status indicator (Default)" },
    StudioOption { value: "tweenly_notification_feed", label: "Tweenly Notification Feed", hint: "@tweenly/notification-feed structured stacked feed card with category rail, timestamp & crisp dismiss" },
    StudioOption { value: "kryptonite_toast", label: "Kryptonite Toast", hint: "Crystalline rim-lit toast card with luminous top beam & frosted surface" },
    StudioOption { value: "rareui_toast", label: "RareUI Toast", hint: "RareUI spring-pop toast card with sliding accent bar & crisp dismiss" },
    StudioOption { value: "spectrum_toast_stack", label: "SpectrumUI Toast Stack", hint: "3D layered hover-expanding SpectrumUI spring toast deck" },
    StudioOption { value: "shadcn_toast", label: "shadcn Toast", hint: "Clean New-York shadcn toast card with structured title, description & action button" },
    StudioOption { value: "beui_toast_stack", label: "BeUI Animated Toast Stack", hint: "BeUI stacked spring-expanding & swipe-dismissable toast stack" },
    StudioOption { value: "chatcn_agent_notification", label: "ChatCN Agent Notification", hint: "Structured ChatCN agent notification with status pill, timestamp & dismiss" },
    StudioOption { value: "uistacks_memory_toast", label: "UIStacks Memory Toast", hint: "Crisp spring pill notification with semantic icon badge & tabular meta" },
    StudioOption { value: "easeui_toast", label: "EaseUI Swipe Stack", hint: "Hover-expanding & swipe-to-dismiss stacked EaseUI toaster" },
    StudioOption { value: "minimal_pill", label: "Minimal Pill", hint: "Compact rounded-full capsule toast with crisp legibility" },
    StudioOption { value: "accent_bar", label: "Accent Edge Bar", hint: "Left-striped semantic bar toast inheriting global accent" },
    StudioOption { value: "glass_toast", label: "Frosted Glass", hint: "Translucent blurred glass toast with subtle specular border" },
];

pub(crate) const OPT_TOAST_POSITION: &[StudioOption] = &[
    StudioOption { value: "top_center", label: "Top Center", hint: "Anchored cleanly at top center of viewport (Default)" },
    StudioOption { value: "top_right", label: "Top Right", hint: "Upper right corner notifications" },
    StudioOption { value: "top_left", label: "Top Left", hint: "Upper left corner notifications" },
    StudioOption { value: "bottom_center", label: "Bottom Center", hint: "Centered above the bottom viewport edge" },
    StudioOption { value: "bottom_right", label: "Bottom Right", hint: "Classic lower-right corner toast stack" },
    StudioOption { value: "bottom_left", label: "Bottom Left", hint: "Lower-left corner notification stack" },
];

pub(crate) const OPT_LINK_HOVER_STYLE: &[StudioOption] = &[
    StudioOption { value: "zenko_underline", label: "Zenko Accent Sweep", hint: "Clean theme underline reveal with subtle tint (Default)" },
    StudioOption { value: "skiper40_bracket", label: "Skiper40 Brackets", hint: "Pure-CSS Skiper40 expanding corner brackets & accent pop on hover" },
    StudioOption { value: "skiper40_arrow_shift", label: "Skiper40 Arrow Shift", hint: "Skiper40 crisp sliding accent underline with gliding arrow glide" },
    StudioOption { value: "skiper40_highlight_fill", label: "Skiper40 Fill Reveal", hint: "Skiper40 bottom-to-top accent highlight wash reveal" },
    StudioOption { value: "slide", label: "VengeanceUI Slide", hint: "Crisp horizontal underline sliding across on hover" },
    StudioOption { value: "double", label: "VengeanceUI Double", hint: "Dual opposing underlines with staggered easing" },
    StudioOption { value: "grow", label: "VengeanceUI Grow", hint: "Thickening primary line with secondary underline trail" },
    StudioOption { value: "strike", label: "VengeanceUI Strike", hint: "Horizontal accent strike-sweep scaling the link text" },
    StudioOption { value: "fade", label: "VengeanceUI Fade", hint: "Soft upward-fading dual underline" },
    StudioOption { value: "pulse", label: "VengeanceUI Pulse", hint: "Snappy vertical pulse flash rising along the baseline" },
    StudioOption { value: "swap", label: "VengeanceUI Swap", hint: "Opposite-direction swapping lines on hover" },
    StudioOption { value: "sweep", label: "VengeanceUI Sweep", hint: "Full link background sweep animation" },
    StudioOption { value: "bounce", label: "VengeanceUI Bounce", hint: "Elastic pill bar compressing beneath lifted link text" },
    StudioOption { value: "arc", label: "VengeanceUI SVG Arc", hint: "Hand-drawn SVG arc stroke under link" },
    StudioOption { value: "scribble", label: "VengeanceUI SVG Scribble", hint: "Organic SVG scribble stroke drawing under link" },
];

pub(crate) const OPT_MODAL_STYLE: &[StudioOption] = &[
    StudioOption { value: "center_morph", label: "Center Morph", hint: "Unfolds smoothly outward from viewport center" },
    StudioOption { value: "scale", label: "Classic Scale", hint: "Crisp fade-and-scale dialog" },
];

pub(crate) const OPT_POPOVER_STYLE: &[StudioOption] = &[
    StudioOption { value: "gooey", label: "Gooey Liquid", hint: "BeUI liquid-neck morphing popover" },
    StudioOption { value: "beui_popover", label: "BeUI Popover", hint: "BeUI spring-anchored floating popover surface" },
    StudioOption { value: "beui_popover_morph", label: "BeUI Morph Popover", hint: "BeUI shared-layout morphing trigger-to-panel popover" },
    StudioOption { value: "crisp", label: "Crisp Card", hint: "Instant clean spring popover" },
];

pub(crate) const OPT_TOKEN_FORMAT: &[StudioOption] = &[
    StudioOption { value: "compact_whole", label: "Compact (417k)", hint: "Clean whole-k / M shorthand with exact hover tooltip (Default)" },
    StudioOption { value: "compact_decimal", label: "Compact 1dp (417.3k)", hint: "One-decimal k / M shorthand with exact hover tooltip" },
    StudioOption { value: "grouped", label: "Grouped (417,340)", hint: "Full comma-separated exact token counts" },
    StudioOption { value: "raw", label: "Raw (417340)", hint: "Unformatted raw integer counts" },
];

pub(crate) const OPT_SKILL_BADGE_STYLE: &[StudioOption] = &[
    StudioOption { value: "aui_memory_chips", label: "Vault & Skill Chips", hint: "Compact monochrome + accent chips for loaded skills & vaults (Default)" },
    StudioOption { value: "chatcn_memory_chip", label: "ChatCN Memory Chip", hint: "ChatCN self-improvement & memory chip with View/Inspect disclosure pill" },
    StudioOption { value: "pill_glow", label: "Soft Pill", hint: "Accent-tinted pill badge with source icon & name" },
    StudioOption { value: "minimal_outline", label: "Hairline Outline", hint: "Crisp hairline border matching the model badge" },
    StudioOption { value: "segmented_tag", label: "Split Kind Tag", hint: "Two-part `SKILL | name` & `VAULT | topic` tag badge" },
    StudioOption { value: "accent_solid", label: "Solid Accent", hint: "High-contrast theme accent badge" },
    StudioOption { value: "compact_chip", label: "Compact Mono", hint: "Quiet small monospace label" },
    StudioOption { value: "hidden", label: "Hidden", hint: "Do not show loaded Zenko skill or vault badges" },
];

pub(crate) const OPT_SKILL_BADGE_PLACEMENT: &[StudioOption] = &[
    StudioOption { value: "header_inline", label: "Header Inline", hint: "Right beside Zenko + model badge on the header row (Default)" },
    StudioOption { value: "below_header", label: "Below Header", hint: "Dedicated clean row between header and Completed steps" },
    StudioOption { value: "steps_row", label: "Next to Steps", hint: "Inline right beside `Completed N steps`" },
];

pub(crate) const OPT_BG_PATTERN: &[StudioOption] = &[
    StudioOption { value: "clean", label: "Clean Matte", hint: "Zero visual noise (default)" },
    StudioOption { value: "dot_grid", label: "Dot Grid", hint: "Subtle architectural dot matrix" },
    StudioOption { value: "tech_grid", label: "Blueprint Grid", hint: "Fine 28px drafting lines" },
    StudioOption { value: "ambient_glow", label: "Ambient Glow", hint: "Soft top radial global accent" },
];

pub(crate) const OPT_DENSITY: &[StudioOption] = &[
    StudioOption { value: "compact", label: "Compact", hint: "Dense layout for maximum info" },
    StudioOption { value: "balanced", label: "Balanced", hint: "Default editorial spacing" },
    StudioOption { value: "spacious", label: "Spacious", hint: "Airy generous whitespace" },
];

pub(crate) const OPT_UI_FONT: &[StudioOption] = &[
    StudioOption { value: "inter", label: "Plus Jakarta", hint: "Clean editorial geometric sans (Default)" },
    StudioOption { value: "geist", label: "Space Grotesk", hint: "Sharp technical display sans" },
    StudioOption { value: "obel_mono", label: "Obel Mono", hint: "Typographic Systems · Variable editorial mono (OFL)" },
    StudioOption { value: "halden", label: "Halden", hint: "Fontzz · Neo-grotesque sans (OFL)" },
    StudioOption { value: "rondel", label: "Rondel", hint: "Fontzz · Precision geometric sans (OFL)" },
    StudioOption { value: "mallow", label: "Mallow", hint: "Fontzz · Friendly rounded sans (OFL)" },
    StudioOption { value: "strata", label: "Strata", hint: "Fontzz · Architectural condensed sans (OFL)" },
    StudioOption { value: "vector", label: "Vector", hint: "Fontzz · Crisp technical sans (OFL)" },
    StudioOption { value: "folio", label: "Folio", hint: "Fontzz · Editorial book serif (OFL)" },
    StudioOption { value: "meridian", label: "Meridian", hint: "Fontzz · Transitional serif (OFL)" },
    StudioOption { value: "ledger", label: "Ledger", hint: "Fontzz · Confident slab serif (OFL)" },
    StudioOption { value: "opaline", label: "Opaline", hint: "Fontzz · High-contrast Didone serif (OFL)" },
    StudioOption { value: "vesper", label: "Vesper", hint: "Fontzz · Sculptural display (OFL)" },
    StudioOption { value: "orbit", label: "Orbit", hint: "Fontzz · Futuristic display (OFL)" },
    StudioOption { value: "diode", label: "Diode", hint: "Fontzz · Modular geometric display (OFL)" },
    StudioOption { value: "system", label: "System UI", hint: "Native OS interface font" },
];

pub(crate) const OPT_MONO_FONT: &[StudioOption] = &[
    StudioOption { value: "obel_mono", label: "Obel Mono", hint: "Typographic Systems · Variable code mono (OFL)" },
    StudioOption { value: "jetbrains", label: "JetBrains Mono", hint: "Default developer mono" },
    StudioOption { value: "signal", label: "Signal", hint: "Fontzz · Crisp engineering mono (OFL)" },
    StudioOption { value: "tally", label: "Tally", hint: "Fontzz · Clean tabular telemetry mono (OFL)" },
    StudioOption { value: "fathom", label: "Fathom", hint: "Fontzz · Warm readable code mono (OFL)" },
    StudioOption { value: "fira", label: "Fira Code", hint: "Classic ligature mono" },
    StudioOption { value: "cascadia", label: "Cascadia Code", hint: "Clean wide monospace" },
    StudioOption { value: "system", label: "System Mono", hint: "Native OS monospace" },
];

pub(crate) const OPT_MOTION: &[StudioOption] = &[
    StudioOption { value: "snappy", label: "Snappy", hint: "140ms fast crisp transitions" },
    StudioOption { value: "fluid_spring", label: "Fluid Spring", hint: "260ms expressive spring bounce" },
    StudioOption { value: "reduced", label: "Reduced", hint: "80ms subtle linear motion" },
    StudioOption { value: "instant", label: "Instant (0ms)", hint: "Zero animation delay" },
];

pub(crate) const OPT_ORB: &[StudioOption] = &[
    StudioOption { value: "liquid_halo", label: "Zenko Fox", hint: "Signature solid Zenko fox silhouette (Default)" },
    StudioOption { value: "fox_geometric", label: "Geometric Fox", hint: "Sharp faceted low-poly fox emblem" },
    StudioOption { value: "fox_line", label: "Minimal Line Fox", hint: "Crisp clean vector outline fox face" },
    StudioOption { value: "fox_cute", label: "Cute Fox", hint: "Friendly rounded fox portrait with soft cheeks" },
    StudioOption { value: "fox_kitsune", label: "Kitsune Mask", hint: "Sleek ceremonial Japanese fox mask silhouette" },
    StudioOption { value: "fox_side", label: "Fox Profile", hint: "Alert sleek side-profile fox head mark" },
    StudioOption { value: "fox_sleeping", label: "Curled Fox", hint: "Cozy minimalist sleeping curled fox emblem" },
    StudioOption { value: "fox_crest", label: "Fox Crest", hint: "Bold symmetrical heraldic shield fox" },
    StudioOption { value: "hidden", label: "Hidden", hint: "Hide agent avatar next to replies" },
];

pub(crate) const OPT_AVATAR_FRAME: &[StudioOption] = &[
    StudioOption { value: "bare", label: "Hidden (No Frame)", hint: "Hide the container frame — show only the clean avatar" },
    StudioOption { value: "squircle", label: "Squircle Badge", hint: "Rounded square container frame" },
    StudioOption { value: "circle", label: "Circle Badge", hint: "Classic circular hairline frame" },
    StudioOption { value: "soft_tint", label: "Accent Soft", hint: "Subtle 12% tinted wash + hairline" },
    StudioOption { value: "accent_solid", label: "Accent Solid", hint: "High-contrast filled color badge" },
    StudioOption { value: "ring", label: "Accent Ring", hint: "Transparent interior with crisp colored outline" },
];

pub(crate) const OPT_USER_AVATAR: &[StudioOption] = &[
    StudioOption { value: "icon_user", label: "Classic User", hint: "User profile glyph from your active icon family (Default)" },
    StudioOption { value: "user_circle", label: "Profile Circle", hint: "Human portrait enclosed in a clean profile ring" },
    StudioOption { value: "user_round", label: "Minimal Human", hint: "Smooth solid human head & shoulders silhouette" },
    StudioOption { value: "user_check", label: "Verified Member", hint: "User profile silhouette with verified checkmark" },
    StudioOption { value: "user_code", label: "Dev Profile", hint: "Human profile paired with developer code mark" },
    StudioOption { value: "user_crown", label: "Workspace Owner", hint: "Human profile silhouette with minimalist crown" },
    StudioOption { value: "user_glasses", label: "Architect Persona", hint: "Minimal human face portrait with spectacles" },
    StudioOption { value: "user_smile", label: "Friendly Portrait", hint: "Warm approachable human face icon" },
    StudioOption { value: "user_hoodie", label: "Builder Silhouette", hint: "Modern hooded human profile silhouette" },
    StudioOption { value: "monogram", label: "Monogram", hint: "Clean typographic initial badge" },
    StudioOption { value: "hidden", label: "Hidden", hint: "Hide user avatar next to outgoing prompts" },
];

pub(crate) const OPT_BTN_STYLE: &[StudioOption] = &[
    StudioOption { value: "solid", label: "Solid", hint: "Filled primary accent button" },
    StudioOption { value: "libraries_metal_fx", label: "Libraries.dev MetalFx", hint: "Liquid-metal wandering halo & specular cursor-tilt rim" },
    StudioOption { value: "vengeance_liquid", label: "VengeanceUI Liquid", hint: "Glossy liquid-glass button with fluid rising accent wave on hover" },
    StudioOption { value: "vengeance_animated", label: "VengeanceUI Animated", hint: "Smooth diagonal moving shine sweep with spring press physics" },
    StudioOption { value: "soft", label: "Soft Tint", hint: "Subtle tinted fill + border" },
    StudioOption { value: "outline", label: "Outline", hint: "Crisp bordered transparent fill" },
    StudioOption { value: "ghost", label: "Ghost", hint: "Borderless hover surface" },
    StudioOption { value: "glass", label: "Glass", hint: "Frosted translucent surface" },
    StudioOption { value: "glow", label: "Glow", hint: "Soft ambient accent glow" },
    StudioOption { value: "tactile3d", label: "3D Tactile", hint: "Physical press depth edge" },
    StudioOption { value: "shimmer", label: "Shimmer", hint: "Animated highlight sweep" },
];

pub(crate) const OPT_BTN_SHAPE: &[StudioOption] = &[
    StudioOption { value: "sharp", label: "Sharp", hint: "3px crisp architectural corners" },
    StudioOption { value: "rounded", label: "Rounded", hint: "Matches global radius" },
    StudioOption { value: "soft", label: "Soft", hint: "12px generous rounded corners" },
    StudioOption { value: "pill", label: "Pill", hint: "Full capsule silhouette" },
];

pub(crate) const OPT_BTN_SIZE: &[StudioOption] = &[
    StudioOption { value: "compact", label: "Compact", hint: "Tighter dense controls" },
    StudioOption { value: "default", label: "Default", hint: "Balanced ergonomic sizing" },
    StudioOption { value: "comfortable", label: "Comfortable", hint: "Roomier touch-friendly targets" },
];

pub(crate) const OPT_BTN_MOTION: &[StudioOption] = &[
    StudioOption { value: "none", label: "None", hint: "Static interaction" },
    StudioOption { value: "subtle_lift", label: "Subtle Lift", hint: "1px hover elevation" },
    StudioOption { value: "scale_press", label: "Scale Press", hint: "Tactile 0.96 press spring" },
    StudioOption { value: "magnetic_glow", label: "Magnetic Glow", hint: "Hover glow + gentle lift" },
];

pub(crate) const OPT_ICON_PACK: &[StudioOption] = &[
    StudioOption { value: "lucide", label: "Lucide", hint: "Clean balanced default stroke vectors" },
    StudioOption { value: "pulsoicon", label: "PulsoIcon", hint: "CityPulso animated React micro-motion icons" },
    StudioOption { value: "iconsax", label: "Iconsax", hint: "Rounded 24px modern linear vectors (free)" },
    StudioOption { value: "hugeicons", label: "Hugeicons Animated", hint: "Soft geometric Hugeicons with spring hover motion" },
    StudioOption { value: "itshover", label: "ItsHover", hint: "Motion-first hover-intent interactive icons" },
    StudioOption { value: "tabler", label: "Tabler Icons", hint: "Precision 24px MIT open-source stroke set" },
    StudioOption { value: "aicanvas", label: "AiCanvas", hint: "Modern AI-interface geometric vectors" },
    StudioOption { value: "humbleicons", label: "Humbleicons", hint: "Neutral minimal hand-crafted MIT UI set" },
    StudioOption { value: "majesticons", label: "Majesticons", hint: "Confident bold-line 24px interface icons" },
    StudioOption { value: "dooicons", label: "Dooicons", hint: "Sculpted smooth-corner contrast UI glyphs" },
];

pub(crate) const OPT_ICON_STYLE: &[StudioOption] = &[
    StudioOption { value: "outline", label: "Outline", hint: "Clean stroked vectors" },
    StudioOption { value: "duotone", label: "Duotone", hint: "Subtle 16% tinted inner fill" },
    StudioOption { value: "solid", label: "Solid", hint: "Filled silhouette glyphs" },
];

pub(crate) const OPT_SURFACE_CARD: &[StudioOption] = &[
    StudioOption { value: "minimal_top", label: "Top Hairline", hint: "Clean minimal surface with top divider only — zero heavy box (Default)" },
    StudioOption { value: "minimal_bottom", label: "Bottom Hairline", hint: "Quiet surface with subtle bottom divider only" },
    StudioOption { value: "borderless", label: "Borderless Fill", hint: "Soft tonal surface fill with zero borders" },
    StudioOption { value: "ghost_hairline", label: "Ghost Outline", hint: "Transparent background with quiet 1px hairline border" },
    StudioOption { value: "flat", label: "Flat Matte", hint: "Zero-border secondary surface tone" },
    StudioOption { value: "bordered", label: "Framed Card", hint: "Classic card background + 1px hairline border" },
    StudioOption { value: "elevated", label: "Elevated Soft", hint: "Ambient floating shadow with borderless edges" },
    StudioOption { value: "glass", label: "Frosted Glass", hint: "Translucent blurred glass surface" },
    StudioOption { value: "spotlight", label: "Accent Edge", hint: "Subtle global accent gradient wash & hairline" },
];

pub(crate) const OPT_CONCISE_BUTTON_STYLE: &[StudioOption] = &[
    StudioOption { value: "split_pill", label: "Split Cycle + Menu", hint: "Dual-segment control: 1-click ZMode cycle + separate profile selector" },
    StudioOption { value: "accent_solid", label: "Accent Solid", hint: "High-contrast filled accent control for Balanced / High / Ultra ZMode" },
    StudioOption { value: "soft_tint", label: "Soft Accent Tint", hint: "Subtle translucent accent wash and hairline border while active" },
    StudioOption { value: "outline_mono", label: "Mono Terminal", hint: "Crisp monospace badge with glowing status dot and precision outline" },
    StudioOption { value: "minimal_ghost", label: "Minimal Ghost", hint: "Ultra-quiet borderless toolbar control highlighting only active state (Default)" },
    StudioOption { value: "glass_pill", label: "Frosted Glass", hint: "Translucent blurred glass pill blending smoothly over chat skins" },
    StudioOption { value: "icon_capsule", label: "Minimal Icon Capsule", hint: "Sleek compact icon-forward pill — ideal with Hover Expand or Icon Only" },
    StudioOption { value: "dot_badge", label: "Status Dot Bare", hint: "Quiet accent indicator dot + compact level label with zero outer chrome" },
    StudioOption { value: "segmented_bar", label: "Inline Mode Bar", hint: "ZMode label plus inline Lite / Balanced / High / Ultra pills directly in chat input" },
];

pub(crate) const OPT_CONCISE_BUTTON_SHAPE: &[StudioOption] = &[
    StudioOption { value: "pill", label: "Full Pill", hint: "Smooth capsule silhouette matching composer pills (Default)" },
    StudioOption { value: "rounded", label: "Rounded Chip", hint: "Compact 8px rounded architectural corners" },
    StudioOption { value: "square", label: "Crisp Square", hint: "Sharp 5px technical developer corners" },
];

pub(crate) const OPT_CONCISE_BUTTON_CHROME: &[StudioOption] = &[
    StudioOption { value: "bordered_filled", label: "Border + Surface", hint: "Crisp 1px border with subtle card background (Default)" },
    StudioOption { value: "border_only", label: "Border Only", hint: "Transparent interior with crisp 1px structural border" },
    StudioOption { value: "background_only", label: "Surface Only", hint: "Borderless soft background tint" },
    StudioOption { value: "minimal_bare", label: "Bare Minimal", hint: "Hide both border and background for pure icon + label" },
];

pub(crate) const OPT_BROWSER_CHROME_STYLE: &[StudioOption] = &[
    StudioOption { value: "minimal", label: "Minimal Bar", hint: "Sleek 32px theme-matched top bar with crisp hairline divider (Default)" },
    StudioOption { value: "compact", label: "Compact Slim", hint: "Ultra-tight 26px bar maximizing vertical viewport space" },
    StudioOption { value: "stealth", label: "Stealth Borderless", hint: "Whisper-thin 24px frameless bar blending straight into page background" },
];

pub(crate) const OPT_BROWSER_WINDOW_CONTROLS: &[StudioOption] = &[
    StudioOption { value: "minimal_glyphs", label: "Minimal Glyphs", hint: "Crisp theme-matched — □ × controls with accent close hover (Default)" },
    StudioOption { value: "macos_dots", label: "Monochrome Dots", hint: "Minimal circular 60/30/10 dots lighting up in your theme accent on hover" },
    StudioOption { value: "pill_icons", label: "Surface Pills", hint: "Soft bordered capsule window buttons matching Zenko cards" },
];

pub(crate) const OPT_BROWSER_BEAM_STYLE: &[StudioOption] = &[
    StudioOption { value: "md", label: "Border Beam (md)", hint: "Smooth rotating full-border beam inheriting your global accent (Default)" },
    StudioOption { value: "aura", label: "Ambient Aura", hint: "Living soft glow radiating gently around the viewport" },
    StudioOption { value: "sm", label: "Beam Compact (sm)", hint: "Crisp slim 2px traveling border beam with focused glow" },
    StudioOption { value: "line", label: "Bottom Horizon (line)", hint: "Minimal animated bottom-edge beam with rising glow bloom" },
    StudioOption { value: "pulse-inner", label: "Pulse Inner", hint: "Contained breathing edge aura hugging inside the frame" },
    StudioOption { value: "pulse-outside", label: "Pulse Outside", hint: "Radiant outward-blooming breathing aura around the frame" },
    StudioOption { value: "orbit", label: "Orbital Dual", hint: "Twin opposing spotlights orbiting the viewport perimeter" },
    StudioOption { value: "corners", label: "Precision Corners", hint: "Illuminated pulsing corner reticles framing the active canvas" },
    StudioOption { value: "none", label: "None (Off)", hint: "Disable border beam & aura animation while keeping cursor or menu" },
];

pub(crate) const OPT_BROWSER_CURSOR_STYLE: &[StudioOption] = &[
    StudioOption { value: "bibata_modern_classic", label: "Bibata Modern Classic", hint: "Rounded jet-black pointer with crisp white border (Default)" },
    StudioOption { value: "bibata_modern_ice", label: "Bibata Modern Ice", hint: "Rounded pure-white pointer with deep black outline" },
    StudioOption { value: "bibata_modern_amber", label: "Bibata Modern Amber", hint: "Signature vibrant amber Bibata rounded pointer" },
    StudioOption { value: "bibata_zenko", label: "Bibata Zenko Accent", hint: "Rounded Bibata pointer tinted in your active theme accent" },
    StudioOption { value: "bibata_original_classic", label: "Bibata Original Classic", hint: "Sharp classic jet-black pointer with white border" },
    StudioOption { value: "bibata_original_ice", label: "Bibata Original Ice", hint: "Sharp classic white pointer with black outline" },
    StudioOption { value: "bibata_original_amber", label: "Bibata Original Amber", hint: "Sharp classic amber pointer with white outline" },
];

pub(crate) const OPT_BROWSER_MENU_POS: &[StudioOption] = &[
    StudioOption { value: "bottom-center", label: "Bottom Center", hint: "Centered floating dock at bottom edge (Default)" },
    StudioOption { value: "bottom-right", label: "Bottom Right", hint: "Tucked cleanly into the bottom-right corner" },
    StudioOption { value: "bottom-left", label: "Bottom Left", hint: "Docked along the bottom-left corner" },
    StudioOption { value: "top-right", label: "Top Right", hint: "Floating pill under the top-right window controls" },
];

pub(crate) const OPT_AGENT_FLOW_PILLAR: &[StudioOption] = &[
    StudioOption {
        value: "chain",
        label: "Sequential Chain (Claude Code)",
        hint: "Interleaved Thinking -> Tool Calls -> Interim Words collapsing into Completed N steps",
    },
    StudioOption {
        value: "parallel_cards",
        label: "Parallel Cards (Thinking + Tools)",
        hint: "Dedicated full-width vertical cards separating Thinking, Tool Calls & Updates cleanly",
    },
    StudioOption {
        value: "unified_thinking",
        label: "Unified Calm Thinking (ChatGPT)",
        hint: "Single animated Thinking / Working status + brief updates with zero tool call clutter",
    },
];

pub(crate) const OPT_EXECUTION_FLOW_MODE: &[StudioOption] = &[
    StudioOption {
        value: "interleaved_chain",
        label: "Chronological Chain (Default)",
        hint: "Thinking -> tool calls -> interim notes -> next thinking; auto-collapses into Completed N steps on finish",
    },
    StudioOption {
        value: "unified_thinking",
        label: "Unified Thinking Only (ChatGPT)",
        hint: "Single calm Thinking/Working animation + optional interim words with tool calls hidden cleanly",
    },
    StudioOption {
        value: "split_two_cards",
        label: "Vertical Cards (Thinking + Tools)",
        hint: "Dedicated full-width vertical cards separating Thinking & reasoning, Tool Calls, and Updates",
    },
    StudioOption {
        value: "tui_stream",
        label: "TUI Tree Stream",
        hint: "Developer terminal trace using monospace tree connectors (├─ │ └─), inline timings & expandable I/O",
    },
    StudioOption {
        value: "step_cards",
        label: "Numbered Step Cards",
        hint: "Distinct STEP 01 / 02 containers grouping each thought, tool batch, and interim note",
    },
    StudioOption {
        value: "uistacks_agent_thread",
        label: "Vertical Thread Spine",
        hint: "Threaded vertical rail with circular step icons, collapsible sub-steps & duration stamps",
    },
    StudioOption {
        value: "compact_rail",
        label: "Compact Timeline Rail",
        hint: "Tight vertical chronological rail with scannable collapsible single-line rows",
    },
    StudioOption {
        value: "live_summary_bar",
        label: "Minimal Summary Strip",
        hint: "Ultra-quiet single-line summary pill expanding inline on click for distraction-free reading",
    },
    StudioOption {
        value: "chatcn_trace_group",
        label: "Structured Trace Group",
        hint: "Nested TraceGroup tree with Handoff markers & specialized tool call disclosures",
    },
    StudioOption {
        value: "grouped_legacy",
        label: "Classic Grouped Summary",
        hint: "Classic stacked summary with aggregated Thought block above a flat Agent Activity list",
    },
];

pub(crate) const OPT_MODE_INDICATOR_STYLE: &[StudioOption] = &[
    StudioOption { value: "subtle_tint", label: "Incognito Canvas Tint (Default)", hint: "Subtle browser-Incognito matte tint + edge frame around the chat canvas when Temporary or Plan mode is active" },
    StudioOption { value: "top_hairline", label: "Top Accent Horizon", hint: "Ultra-thin 2px theme-accent line along the top edge of the canvas" },
    StudioOption { value: "corner_watermark", label: "Corner Watermark", hint: "Quiet floating watermark glyph in the background with zero border" },
    StudioOption { value: "none", label: "None", hint: "Show only the floating mode menu without altering the canvas backdrop" },
];

pub(crate) const OPT_MODE_FLOAT_MENU_STYLE: &[StudioOption] = &[
    StudioOption { value: "floating_pill", label: "Floating Capsule (Default)", hint: "Zenko-style floating pill with mode indicator, Save/Approve & Exit controls" },
    StudioOption { value: "glass_bar", label: "Frosted Glass Bar", hint: "Translucent blurred glass floating toolbar matching ZBrowser HUD" },
    StudioOption { value: "minimal_chip", label: "Minimal Chip", hint: "Compact low-profile floating tag with quick action icons" },
    StudioOption { value: "compact_badge", label: "Quiet Corner Badge", hint: "Smallest discreet floating badge showing active mode only" },
];

pub(crate) const OPT_MODE_FLOAT_MENU_POSITION: &[StudioOption] = &[
    StudioOption { value: "top_center", label: "Top Center (Default)", hint: "Floats cleanly near the top center of the chat canvas" },
    StudioOption { value: "bottom_above_composer", label: "Above Composer", hint: "Floats directly above your chat input box like Zenko Task" },
    StudioOption { value: "top_right", label: "Top Right", hint: "Tucked quietly near the top-right edge clear of the Right Dock" },
    StudioOption { value: "bottom_right", label: "Bottom Right", hint: "Tucked near the bottom-right corner above the dock area" },
];

pub(crate) const OPT_TIMESTAMP_FORMAT: &[StudioOption] = &[
    StudioOption { value: "time_12h", label: "12-Hour (04:39 PM)", hint: "Clean 12-hour clock timestamp (Default)" },
    StudioOption { value: "time_24h", label: "24-Hour (16:39)", hint: "Compact monospace 24-hour timestamp" },
    StudioOption { value: "relative", label: "Relative (2m ago)", hint: "Human-friendly elapsed time since each message" },
];

pub(crate) const OPT_MEMORY_BADGE_STYLE: &[StudioOption] = &[
    StudioOption { value: "inherit", label: "Match Skill Badges (Default)", hint: "Follows your Skill Badges visual style automatically" },
    StudioOption { value: "aui_memory_chips", label: "Memory Chips", hint: "Clean semantic chips with diff/change badges" },
    StudioOption { value: "chatcn_memory_chip", label: "ChatCN Memory Chips", hint: "Structured pill chips with accent dot indicators" },
    StudioOption { value: "compact_pills", label: "Compact Pills", hint: "Low-profile hairline pills for Research, Brain, Wiki & Memory" },
    StudioOption { value: "minimal_text", label: "Minimal Text", hint: "Quiet inline monospace labels without pill chrome" },
    StudioOption { value: "hidden", label: "Hidden", hint: "Hide Memory & Vault context badges in chat" },
];

pub(crate) const OPT_MEMORY_BADGE_PLACEMENT: &[StudioOption] = &[
    StudioOption { value: "inherit", label: "Match Skill Badges (Default)", hint: "Follows Skill Badges placement automatically" },
    StudioOption { value: "header_inline", label: "Header Inline", hint: "Inline beside Zenko & model badge" },
    StudioOption { value: "below_header", label: "Below Header", hint: "Dedicated quiet row right below message header" },
    StudioOption { value: "steps_row", label: "Beside Completed Steps", hint: "Aligned with Completed N steps summary row" },
];

pub(crate) const OPT_ARTIFACT_DISPLAY_STYLE: &[StudioOption] = &[
    StudioOption { value: "rich", label: "Rich Interactive (Default)", hint: "Full interactive Zenko / ChatCN structured artifact renderer" },
    StudioOption { value: "compact", label: "Compact Card", hint: "Tight condensed monochrome card with minimal vertical footprint" },
    StudioOption { value: "raw", label: "Plain Code Block", hint: "Render as a standard monospace code block" },
    StudioOption { value: "hidden", label: "Hidden", hint: "Hide this artifact renderer inline" },
];

/// Canonical universal border override table shared across all independently customizable components.
pub(crate) const OPT_CHROME_BORDER: &[StudioOption] = &[
    StudioOption { value: "inherit", label: "Default", hint: "Follow the component style's built-in border" },
    StudioOption { value: "hairline", label: "Hairline 1px", hint: "Crisp 1px neutral border using global border token" },
    StudioOption { value: "crisp", label: "Strong Edge", hint: "Higher-contrast 1px border using border-strong" },
    StudioOption { value: "accent_edge", label: "Accent Hairline", hint: "Subtle theme-accent hairline outline" },
    StudioOption { value: "accent_left", label: "Accent Left Rail", hint: "2px global accent edge along the left side" },
    StudioOption { value: "dashed", label: "Dashed", hint: "Technical dashed structural hairline" },
    StudioOption { value: "none", label: "Borderless", hint: "Remove outer border completely" },
];

/// Canonical universal corner radius override table shared across independently customizable components.
pub(crate) const OPT_CHROME_RADIUS: &[StudioOption] = &[
    StudioOption { value: "inherit", label: "Default", hint: "Follow the component's built-in corner radius" },
    StudioOption { value: "none", label: "Square (0px)", hint: "Crisp zero-radius architectural corners" },
    StudioOption { value: "sharp", label: "Sharp (4px)", hint: "Tight 4px technical corners" },
    StudioOption { value: "subtle", label: "Subtle (8px)", hint: "Clean restrained 8px rounding" },
    StudioOption { value: "rounded", label: "Rounded (12px)", hint: "Balanced smooth 12px card radius" },
    StudioOption { value: "soft", label: "Soft (16px)", hint: "Generous 16px pillowy corners" },
    StudioOption { value: "pill", label: "Pill (Full)", hint: "Full capsule silhouette" },
];

/// Canonical universal background override table (strictly inheriting global 60/30/10 theme tokens).
pub(crate) const OPT_CHROME_BG: &[StudioOption] = &[
    StudioOption { value: "inherit", label: "Default", hint: "Follow the component style's built-in surface fill" },
    StudioOption { value: "transparent", label: "Transparent", hint: "Clear background revealing the canvas beneath" },
    StudioOption { value: "canvas", label: "Canvas", hint: "Matches main workspace canvas background" },
    StudioOption { value: "surface", label: "Surface", hint: "Secondary matte surface fill" },
    StudioOption { value: "card", label: "Card", hint: "Elevated card surface fill" },
    StudioOption { value: "accent_tint", label: "Accent Tint", hint: "Soft global accent wash over surface" },
    StudioOption { value: "accent_solid", label: "Solid Accent", hint: "High-contrast filled primary accent surface" },
];

pub(crate) const OPT_CHAIN_RADIUS: &[StudioOption] = &[
    StudioOption { value: "inherit", label: "Match Global Radius", hint: "Follow your global corner radius automatically (Default)" },
    StudioOption { value: "sharp", label: "Crisp Sharp (4px)", hint: "Architectural technical corners" },
    StudioOption { value: "rounded", label: "Balanced (10px)", hint: "Clean modern rounded frame" },
    StudioOption { value: "soft", label: "Soft Large (16px)", hint: "Generous sculpted card corners" },
];

pub(crate) const OPT_CHAIN_PADDING: &[StudioOption] = &[
    StudioOption { value: "compact", label: "Compact", hint: "Tight high-density interior padding" },
    StudioOption { value: "balanced", label: "Balanced (Default)", hint: "Clean comfortable spacing around nodes" },
    StudioOption { value: "spacious", label: "Spacious", hint: "Airy breathing room inside the chain container" },
];

pub(crate) const OPT_WELCOME_LAYOUT: &[StudioOption] = &[
    StudioOption { value: "centered_composer", label: "Centered Hero + Composer", hint: "Vertically centers greeting, composer & starter chips on empty chats (Default)" },
    StudioOption { value: "top_hero", label: "Top Hero + Bottom Dock", hint: "Classic top welcome hero with composer anchored to bottom" },
    StudioOption { value: "compact_greeting", label: "Compact Inline Greeting", hint: "Minimal one-line greeting above centered composer" },
    StudioOption { value: "minimal_blank", label: "Pure Minimal Canvas", hint: "Zero welcome copy — just your avatar & composer" },
];

pub(crate) const OPT_WELCOME_STARTER_STYLE: &[StudioOption] = &[
    StudioOption { value: "minimal_chips", label: "Minimal Chips (Default)", hint: "Quiet single-row hairline prompt pills under the composer" },
    StudioOption { value: "hairline_cards", label: "3-Column Hairline Cards", hint: "Structured starter cards with icon, title, and subtitle" },
    StudioOption { value: "prompt_list", label: "Compact Prompt List", hint: "Minimal borderless vertical suggestion rows" },
    StudioOption { value: "hidden", label: "Hidden", hint: "Hide starter suggestions on empty chats" },
];

pub(crate) const OPT_TURN_SPACING: &[StudioOption] = &[
    StudioOption { value: "compact", label: "Compact", hint: "Tighter vertical rhythm for long coding sessions" },
    StudioOption { value: "balanced", label: "Balanced (Default)", hint: "Comfortable editorial separation between turns" },
    StudioOption { value: "airy", label: "Airy", hint: "Generous calm whitespace between user & assistant turns" },
];

pub(crate) const OPT_PROSE_DENSITY: &[StudioOption] = &[
    StudioOption { value: "compact", label: "Compact Technical", hint: "Dense line-height for code-heavy engineering replies" },
    StudioOption { value: "comfortable", label: "Comfortable (Default)", hint: "Balanced everyday reading rhythm" },
    StudioOption { value: "editorial", label: "Editorial Relaxed", hint: "Generous line-height & paragraph breathing room" },
];

pub(crate) const OPT_ASSISTANT_SURFACE_BORDER: &[StudioOption] = &[
    StudioOption { value: "inherit", label: "Match Stream Layout (Default)", hint: "Follows the active Chat Stream Layout automatically" },
    StudioOption { value: "hairline", label: "Hairline 1px", hint: "Crisp 1px neutral structural border around each reply" },
    StudioOption { value: "accent_left", label: "Accent Left Rail", hint: "2px global accent edge along the left of assistant turns" },
    StudioOption { value: "top_rule", label: "Top Hairline Rule", hint: "Minimal top divider separating turns without a box" },
    StudioOption { value: "dashed", label: "Technical Dashed", hint: "Architectural dashed hairline around replies" },
    StudioOption { value: "none", label: "Borderless", hint: "Pure borderless editorial text directly on canvas" },
];

pub(crate) const OPT_ASSISTANT_SURFACE_BG: &[StudioOption] = &[
    StudioOption { value: "inherit", label: "Match Stream Layout (Default)", hint: "Follows the active Chat Stream Layout automatically" },
    StudioOption { value: "transparent", label: "Transparent", hint: "Pure canvas backdrop with zero container fill" },
    StudioOption { value: "surface_tint", label: "Subtle Surface Tint", hint: "Quiet translucent secondary surface behind replies" },
    StudioOption { value: "card_solid", label: "Solid Card", hint: "Opaque card surface separating replies clearly" },
    StudioOption { value: "canvas_match", label: "Canvas Match", hint: "Matte canvas fill for crisp framed separation" },
];

pub(crate) const OPT_USER_BUBBLE_BORDER: &[StudioOption] = &[
    StudioOption { value: "inherit", label: "Match Bubble Preset (Default)", hint: "Follows your chosen User Bubble style automatically" },
    StudioOption { value: "hairline", label: "Hairline 1px", hint: "Clean 1px neutral structural border" },
    StudioOption { value: "accent_edge", label: "Accent Hairline", hint: "Subtle theme-accent hairline outline" },
    StudioOption { value: "dashed", label: "Dashed Outline", hint: "Technical dashed border around user prompts" },
    StudioOption { value: "none", label: "Borderless", hint: "Zero outer border on user bubbles" },
];

pub(crate) const OPT_USER_BUBBLE_BG: &[StudioOption] = &[
    StudioOption { value: "inherit", label: "Match Bubble Preset (Default)", hint: "Follows your chosen User Bubble style automatically" },
    StudioOption { value: "card", label: "Solid Card", hint: "Matte card fill matching global card surface" },
    StudioOption { value: "surface", label: "Secondary Surface", hint: "Quieter secondary tone" },
    StudioOption { value: "accent_tint", label: "Soft Accent Tint", hint: "12% global accent wash" },
    StudioOption { value: "accent_solid", label: "Solid Accent", hint: "High-contrast primary accent fill" },
    StudioOption { value: "transparent", label: "Transparent", hint: "Clear background showing chat canvas" },
];

pub(crate) const OPT_ELEMENT_BORDER_STYLE: &[StudioOption] = &[
    StudioOption { value: "inherit", label: "Match Element Chrome (Default)", hint: "Follows global Element Chrome preset" },
    StudioOption { value: "hairline", label: "Hairline 1px", hint: "Clean 1px structural border across code, diffs & terminal" },
    StudioOption { value: "crisp", label: "Crisp High-Contrast", hint: "Sharper elevated border weight on embedded cards" },
    StudioOption { value: "accent_left", label: "Accent Left Rail", hint: "2px theme accent left border on embedded blocks" },
    StudioOption { value: "dashed", label: "Technical Dashed", hint: "Dashed architectural borders around rich blocks" },
    StudioOption { value: "none", label: "Borderless", hint: "Remove borders on code, diffs, terminal & tool cards" },
];

pub(crate) const OPT_ELEMENT_BG_STYLE: &[StudioOption] = &[
    StudioOption { value: "inherit", label: "Match Element Chrome (Default)", hint: "Follows global Element Chrome preset" },
    StudioOption { value: "surface", label: "Secondary Surface", hint: "Uniform quiet surface backdrop" },
    StudioOption { value: "card", label: "Solid Card", hint: "Elevated card fill for strong contrast" },
    StudioOption { value: "canvas", label: "Canvas Match", hint: "Blends into the primary workspace background" },
    StudioOption { value: "tinted", label: "Subtle Accent Wash", hint: "Whisper-light accent surface wash" },
    StudioOption { value: "transparent", label: "Transparent", hint: "Zero container background fill" },
];

pub(crate) const OPT_COMPOSER_BORDER_STYLE: &[StudioOption] = &[
    StudioOption { value: "inherit", label: "Match Shell Style (Default)", hint: "Uses the active Composer Shell border" },
    StudioOption { value: "hairline", label: "Hairline 1px", hint: "Crisp neutral 1px border" },
    StudioOption { value: "crisp", label: "Crisp Strong Edge", hint: "Higher-contrast frame around input box" },
    StudioOption { value: "accent_focus", label: "Accent Top Edge", hint: "Subtle global accent top edge highlight" },
    StudioOption { value: "dashed", label: "Technical Dashed", hint: "Dashed architectural input frame" },
    StudioOption { value: "none", label: "Borderless", hint: "No outer border around the composer" },
];

pub(crate) const OPT_COMPOSER_BG_STYLE: &[StudioOption] = &[
    StudioOption { value: "inherit", label: "Match Shell Style (Default)", hint: "Uses the active Composer Shell surface" },
    StudioOption { value: "surface", label: "Secondary Surface", hint: "Matte secondary surface fill" },
    StudioOption { value: "card", label: "Solid Card", hint: "Elevated opaque card background" },
    StudioOption { value: "glass", label: "Frosted Glass", hint: "Translucent blurred backdrop" },
    StudioOption { value: "canvas", label: "Canvas Match", hint: "Matches main matte background" },
    StudioOption { value: "transparent", label: "Transparent", hint: "Zero background fill" },
];

pub(crate) const OPT_COMPOSER_RADIUS_STYLE: &[StudioOption] = &[
    StudioOption { value: "inherit", label: "Match Shell Style (Default)", hint: "Uses the active Composer Shell radius" },
    StudioOption { value: "sharp", label: "Sharp (6px)", hint: "Clean architectural corners" },
    StudioOption { value: "rounded", label: "Rounded (16px)", hint: "Balanced smooth corners" },
    StudioOption { value: "pill", label: "Sculpted Capsule (26px)", hint: "Generous capsule rounding" },
];

pub(crate) const OPT_SIDEBAR_BORDER_STYLE: &[StudioOption] = &[
    StudioOption { value: "inherit", label: "Match Frame Style (Default)", hint: "Follows active sidebar frame border" },
    StudioOption { value: "hairline", label: "Hairline 1px", hint: "Crisp subtle 1px divider edge" },
    StudioOption { value: "none", label: "Borderless", hint: "Zero divider line between sidebar and canvas" },
];

pub(crate) const OPT_SIDEBAR_BG_STYLE: &[StudioOption] = &[
    StudioOption { value: "inherit", label: "Match Frame Style (Default)", hint: "Follows active sidebar frame surface" },
    StudioOption { value: "surface", label: "Secondary Surface", hint: "Classic matte surface tone" },
    StudioOption { value: "canvas", label: "Canvas Match", hint: "Blends seamlessly with main background" },
    StudioOption { value: "card", label: "Card Surface", hint: "Slightly elevated card tone" },
    StudioOption { value: "glass", label: "Frosted Glass", hint: "Translucent glass backdrop" },
];

pub(crate) const OPT_COLLAPSED_RAIL_STYLE: &[StudioOption] = &[
    StudioOption { value: "floating_pill", label: "Floating Rail (Default)", hint: "Detached rounded vertical rail with quick Search, Projects & Chats" },
    StudioOption { value: "flush_rail", label: "Flush Edge Rail", hint: "Full-height docked left hairline rail" },
    StudioOption { value: "minimal_toggle", label: "Minimal Expand Button", hint: "Single floating corner expand button for maximum canvas width" },
];

pub(crate) const OPT_DOCK_BORDER_STYLE: &[StudioOption] = &[
    StudioOption { value: "inherit", label: "Match Dock Style (Default)", hint: "Follows active Right Dock shell border" },
    StudioOption { value: "hairline", label: "Hairline 1px", hint: "Clean 1px border around the dock" },
    StudioOption { value: "crisp", label: "Crisp Edge", hint: "Stronger high-contrast dock outline" },
    StudioOption { value: "none", label: "Borderless", hint: "Zero outer border on the dock" },
];

pub(crate) const OPT_DOCK_BG_STYLE: &[StudioOption] = &[
    StudioOption { value: "inherit", label: "Match Dock Style (Default)", hint: "Follows active Right Dock shell surface" },
    StudioOption { value: "surface", label: "Secondary Surface", hint: "Matte surface dock background" },
    StudioOption { value: "card", label: "Solid Card", hint: "Elevated card dock surface" },
    StudioOption { value: "glass", label: "Frosted Glass", hint: "Translucent glass dock backdrop" },
    StudioOption { value: "transparent", label: "Transparent", hint: "Floating borderless icons with zero backdrop" },
];

pub(crate) const OPT_GRAPH_STYLE: &[StudioOption] = &[
    StudioOption { value: "universe", label: "Cosmic Universe (Default)", hint: "Deep-field starlight dust, concentric orbital rings, luminous nebula hubs & constellation pulses on hover" },
    StudioOption { value: "flowchart", label: "Graph Flowchart", hint: "Structured left-to-right directed flowchart cards with domain accents, dot-grid canvas & smooth elbow connectors" },
    StudioOption { value: "obsidian", label: "Obsidian Minimal", hint: "Clean flat Obsidian circle graph with crisp hairline edges and zero visual clutter" },
    StudioOption { value: "neural_circuit", label: "Neural Circuit", hint: "Precision blueprint grid, octagonal IC nodes, 90° routed PCB traces & live signal packets on hover" },
];

pub(crate) const OPT_GRAPH_LABEL_MODE: &[StudioOption] = &[
    StudioOption { value: "hover_connected", label: "Hover & Connected Only (Default)", hint: "Clean uncluttered canvas at rest — hovering any node animates its neighborhood and reveals ONLY connected node names" },
    StudioOption { value: "hubs_only", label: "Top Hubs + Hover", hint: "Keep God Node hub titles visible and reveal neighbor names smoothly on hover" },
    StudioOption { value: "always", label: "All Visible Labels", hint: "Show labels across nodes dynamically based on camera zoom depth" },
    StudioOption { value: "none", label: "Hidden", hint: "Pure geometry mode with zero floating text labels" },
];

pub(crate) const OPT_GRAPH_LAYOUT: &[StudioOption] = &[
    StudioOption { value: "force", label: "Force Physics (Default)", hint: "Organic Obsidian force-directed graph layout" },
    StudioOption { value: "clusters", label: "Community Clusters", hint: "Groups Leiden/Louvain communities into crisp islands" },
    StudioOption { value: "radial", label: "Radial Hub", hint: "Places God Nodes near center with rings outward" },
];

pub(crate) const OPT_GRAPH_SIZE_METRIC: &[StudioOption] = &[
    StudioOption { value: "centrality", label: "God-Node Centrality (Default)", hint: "Sizes nodes by structural importance across communities" },
    StudioOption { value: "degree", label: "Connection Degree", hint: "Sizes nodes directly by number of links" },
    StudioOption { value: "uniform", label: "Uniform Minimal", hint: "Equal clean node radius for dense topologies" },
];

pub(crate) const OPT_GRAPH_HUD_STYLE: &[StudioOption] = &[
    StudioOption { value: "floating_cards", label: "Floating Glass Cards (Default)", hint: "Detached translucent control & inspector cards over the canvas" },
    StudioOption { value: "minimal_strip", label: "Minimal Top Strip", hint: "Compact low-profile single-bar HUD maximizing canvas area" },
    StudioOption { value: "bordered_panel", label: "Docked Hairline Panels", hint: "Flush full-height inspector & filter side drawers" },
];

pub(crate) const OPT_CRON_CARD_STYLE: &[StudioOption] = &[
    StudioOption { value: "uistacks_scheduled_task", label: "UIStacks Scheduled Task", hint: "Structured schedule cards with cadence pills, live toggle, next run & Run Now (Default)" },
    StudioOption { value: "uistacks_run_schedule", label: "UIStacks Run Schedule", hint: "Timeline cadence board showing weekly/daily schedule slots, last run status & quick trigger" },
    StudioOption { value: "compact_list", label: "Compact Cron List", hint: "Classic dense single-row cron job cards" },
];

pub(crate) const OPT_AGENT_ROSTER_STYLE: &[StudioOption] = &[
    StudioOption { value: "uistacks_agent_roster", label: "UIStacks Agent Roster", hint: "Structured agent cards with role badge, live state pulse, model tag & token budget (Default)" },
    StudioOption { value: "chatcn_subagent", label: "ChatCN Subagent & Handoff", hint: "ChatCN subagent delegation cards with Handoff transition pills & workspace status" },
    StudioOption { value: "compact_cards", label: "Compact Cards", hint: "Tight 2-column subagent summary tiles" },
    StudioOption { value: "minimal_rows", label: "Minimal Rows", hint: "Monospace status rows without outer card frames" },
];

pub(crate) const OPT_DIVIDER_STYLE: &[StudioOption] = &[
    StudioOption { value: "classic_line", label: "Classic Hairline (Default)", hint: "Quiet horizontal divider line with centered label" },
    StudioOption { value: "chatcn_divider", label: "ChatCN Conversation Divider", hint: "Centered ChatCN divider framing day/session boundaries" },
    StudioOption { value: "aui_day_separator", label: "Assistant-UI Day Divider", hint: "Assistant-UI architectural day-boundary separator with crisp uppercase tag" },
    StudioOption { value: "pill_badge", label: "Pill Badge", hint: "Centered rounded capsule sitting cleanly across a faint hairline" },
    StudioOption { value: "dotted_label", label: "Dotted Editorial", hint: "Subtle dotted rule with monospace uppercase separator tag" },
    StudioOption { value: "accent_hairline", label: "Accent Hairline", hint: "Theme-accent faded gradient rule framing the centered divider label" },
];

pub(crate) const OPT_MARKDOWN_STYLE: &[StudioOption] = &[
    StudioOption { value: "default", label: "Zenko Classic Theme (Default)", hint: "Classic Zenko Markdown theme with accent headings, accent bold emphasis, tinted inline code & animated underline links" },
    StudioOption { value: "chatcn_markdown", label: "ChatCN Clean Monochrome", hint: "Quiet neutral ChatCN editorial prose with structured surface inline code pills" },
    StudioOption { value: "compact_docs", label: "Compact Technical Docs", hint: "Tighter line height, sharp rule dividers & dense engineering typography" },
    StudioOption { value: "editorial_warm", label: "Editorial Accent Rail", hint: "Relaxed prose rhythm with accented blockquote rails and subtle key highlights" },
    StudioOption { value: "terminal_mono", label: "Developer Mono Docs", hint: "Crisp monospace-flavored headings & compact technical layout" },
];

pub(crate) const OPT_TURN_META_MODEL_POSITION: &[StudioOption] = &[
    StudioOption { value: "top", label: "Top Header (Default)", hint: "Display the model badge next to Zenko above Worked for" },
    StudioOption { value: "bottom", label: "Bottom Footer", hint: "Display the model name in the bottom telemetry line" },
    StudioOption { value: "both", label: "Top & Bottom", hint: "Show the model badge in the top header and repeat it in the footer" },
    StudioOption { value: "hidden", label: "Hidden", hint: "Hide the model name from assistant turns" },
];

pub(crate) const OPT_UISTACKS_CONNECTORS_VARIANT: &[StudioOption] = &[
    StudioOption { value: "uistacks_strip", label: "UIStacks Connectors Strip", hint: "Interactive connector pills with live active dots (Default)" },
    StudioOption { value: "compact_dots", label: "Compact Status Dots", hint: "Minimal inline status indicators with connector names" },
    StudioOption { value: "minimal_count", label: "Connected Count Pill", hint: "Single compact pill showing active connector count" },
];

pub(crate) const OPT_UISTACKS_CHAT_SEARCH_VARIANT: &[StudioOption] = &[
    StudioOption { value: "floating", label: "Floating Pill Bar", hint: "Rounded floating conversation search capsule with match counter (Default)" },
    StudioOption { value: "inline_bar", label: "Docked Inline Bar", hint: "Crisp full-width search bar tucked neatly below the header" },
];

pub(crate) const OPT_NOTICE_BANNER_STYLE: &[StudioOption] = &[
    StudioOption { value: "chatcn_banners", label: "ChatCN Notices & Banners (Default)", hint: "Dedicated RateLimitBanner (429), SafetyNotice (policy) & SystemNotice cards" },
    StudioOption { value: "compact_strip", label: "Compact Notice Strip", hint: "Low-profile single-row notice banners above composer and inside chat" },
    StudioOption { value: "minimal_inline", label: "Minimal Inline Notice", hint: "Quiet borderless status text with inline action link" },
];

pub(crate) const OPT_SELECTION_TOOLBAR_STYLE: &[StudioOption] = &[
    StudioOption { value: "chatcn_floating", label: "ChatCN Selection Toolbar (Default)", hint: "Floating action bar on highlighted assistant text: Quote, Explain, Follow-up, Copy" },
    StudioOption { value: "compact_pill", label: "Compact Pill Bar", hint: "Minimal icon-first floating selection toolbar" },
    StudioOption { value: "hidden", label: "Disabled", hint: "Hide floating toolbar when highlighting message text" },
];

pub(crate) const OPT_MODEL_FALLBACK_STYLE: &[StudioOption] = &[
    StudioOption { value: "uistacks_model_fallback", label: "UIStacks Model Fallback", hint: "Visual ordered priority chain with Primary -> Fallback badges, reorder & quick add/remove (Default)" },
    StudioOption { value: "classic_input", label: "Classic Comma Input", hint: "Single-line monospace comma-separated fallback model list" },
];

pub(crate) const OPT_MCP_SERVERS_STYLE: &[StudioOption] = &[
    StudioOption { value: "uistacks_mcp_servers", label: "UIStacks MCP Servers", hint: "Connector cards with transport badge, live health dot, command preview & delete action (Default)" },
    StudioOption { value: "compact_rows", label: "Compact Rows", hint: "Classic compact server list rows" },
];

pub(crate) const OPT_AGENT_BUILDER_STYLE: &[StudioOption] = &[
    StudioOption { value: "uistacks_agent_builder", label: "UIStacks Agent Builder", hint: "Visual modular workflow card for goal, trigger cadence, tools, model & verification check (Default)" },
    StudioOption { value: "compact_form", label: "Compact Form", hint: "Classic minimal stacked goal loop form" },
];

pub(crate) const OPT_CHAIN_CARD_STYLE: &[StudioOption] = &[
    StudioOption { value: "subtle_surface", label: "Subtle Surface", hint: "Quiet tonal container blending cleanly into the chat stream (Default)" },
    StudioOption { value: "elevated_card", label: "Elevated Card", hint: "Distinct sculpted card surface with crisp depth separation" },
    StudioOption { value: "flat_panel", label: "Flat Matte Panel", hint: "Solid secondary fill with crisp edges and zero drop shadow" },
    StudioOption { value: "glass_surface", label: "Frosted Glass", hint: "Translucent blurred backdrop letting canvas texture breathe" },
    StudioOption { value: "transparent", label: "Frameless Flow", hint: "Zero outer box — renders the hierarchy directly on the chat canvas" },
];

pub(crate) const OPT_CHAIN_BORDER_STYLE: &[StudioOption] = &[
    StudioOption { value: "hairline", label: "Hairline Border", hint: "Clean 1px neutral structural border around the chain container (Default)" },
    StudioOption { value: "accent_rail", label: "Accent Left Rail", hint: "2px global accent edge along the left side with borderless remaining edges" },
    StudioOption { value: "dashed", label: "Technical Dashed", hint: "Architectural dashed hairline framing the execution chain" },
    StudioOption { value: "double_edge", label: "Top & Bottom Rule", hint: "Minimal editorial rules along top and bottom only" },
    StudioOption { value: "none", label: "Borderless", hint: "Zero borders for an uninterrupted editorial flow" },
];

pub(crate) const OPT_CHAIN_BG_FILL: &[StudioOption] = &[
    StudioOption { value: "surface_tint", label: "Surface Tint", hint: "Soft translucent secondary surface fill (Default)" },
    StudioOption { value: "card_solid", label: "Solid Card", hint: "Opaque card surface background matching cards & panels" },
    StudioOption { value: "canvas_match", label: "Canvas Match", hint: "Matches main background tone with crisp inner separation" },
    StudioOption { value: "accent_wash", label: "Subtle Accent Wash", hint: "Whisper-light 4% active accent wash over secondary surface" },
    StudioOption { value: "transparent", label: "Transparent", hint: "Completely transparent backdrop showing the chat canvas" },
];

pub(crate) const OPT_CHAIN_CONNECTOR_STYLE: &[StudioOption] = &[
    StudioOption { value: "solid_rail", label: "Continuous Rail", hint: "Clean vertical guide rail connecting thoughts, tools, and interim notes (Default)" },
    StudioOption { value: "tree_ascii", label: "TUI Tree (├─ └─)", hint: "Terminal-style box-drawing tree branches connecting every chronological step" },
    StudioOption { value: "dotted_rail", label: "Dotted Guide", hint: "Fine dotted architectural guide line between steps" },
    StudioOption { value: "step_nodes", label: "Numbered Nodes", hint: "Indexed circular step badges along the hierarchy spine" },
    StudioOption { value: "none", label: "No Connector", hint: "Clean indented hierarchy without vertical lines" },
];

pub(crate) const OPT_CARD_BORDER_STYLE: &[StudioOption] = &[
    StudioOption { value: "inherit", label: "Match Card Surface", hint: "Follow the active Card Surface preset automatically (Default)" },
    StudioOption { value: "hairline", label: "Hairline 1px", hint: "Uniform 1px neutral border across cards and panels" },
    StudioOption { value: "crisp", label: "High-Contrast Edge", hint: "Stronger crisp structural border for high-precision readability" },
    StudioOption { value: "accent_top", label: "Accent Top Edge", hint: "Subtle theme accent top hairline with quiet neutral sides" },
    StudioOption { value: "accent_left", label: "Accent Left Rail", hint: "2px theme accent rail on the left edge of cards" },
    StudioOption { value: "dashed", label: "Technical Dashed", hint: "Subtle dashed outline across card containers" },
    StudioOption { value: "none", label: "Borderless", hint: "Remove card outlines globally across panels and tiles" },
];

pub(crate) const OPT_CARD_BG_STYLE: &[StudioOption] = &[
    StudioOption { value: "inherit", label: "Match Card Surface", hint: "Follow the active Card Surface preset automatically (Default)" },
    StudioOption { value: "card", label: "Solid Card", hint: "Dedicated elevated card surface fill" },
    StudioOption { value: "surface", label: "Secondary Matte", hint: "Quieter secondary surface tone across panels" },
    StudioOption { value: "elevated", label: "Soft Raised", hint: "Card surface paired with subtle ambient elevation shadow" },
    StudioOption { value: "tinted", label: "Accent Wash", hint: "Subtle 4% active accent wash blended into card fill" },
    StudioOption { value: "transparent", label: "Transparent", hint: "Clear card interior revealing the underlying canvas" },
];

pub(crate) const OPT_BORDER_CONTRAST: &[StudioOption] = &[
    StudioOption { value: "subtle", label: "Subtle", hint: "Whisper-quiet low-contrast hairline dividers" },
    StudioOption { value: "normal", label: "Balanced (Default)", hint: "Clean standard structural separation" },
    StudioOption { value: "strong", label: "Crisp", hint: "High-clarity structural borders for dense dashboards & settings" },
];

#[derive(Debug, Clone, Copy, Serialize)]
pub struct SettingsPageSchema {
    pub id: &'static str,
    pub label: &'static str,
    pub subtitle: &'static str,
    pub icon: &'static str,
    pub keywords: &'static [&'static str],
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct SettingsGroupSchema {
    pub id: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    pub pages: &'static [SettingsPageSchema],
}

/// Declarative full-screen Settings Studio navigation hierarchy served via `/api/bootstrap`.
/// Keeps Settings categories, labels, subtitles, icons, and search keywords 100% centralized in Rust.
pub const SETTINGS_STUDIO_SCHEMA: &[SettingsGroupSchema] = &[
    SettingsGroupSchema {
        id: "core",
        label: "Core & Models",
        description: "Providers, model routing, workspace scope, budget, and policy.",
        pages: &[
            SettingsPageSchema {
                id: "providers",
                label: "Providers & Models",
                subtitle: "Choose a provider, store your API key in vault.enc, and pick lead and fast models.",
                icon: "cpu",
                keywords: &[
                    "provider", "model", "api", "key", "free", "openrouter", "groq", "mistral",
                    "opencode", "zen", "gemini", "sambanova", "cerebras", "nvidia", "cohere",
                    "cloudflare", "scaleway", "huggingface", "openai", "codex", "chatgpt",
                    "oauth", "deepseek", "xai",
                    "fireworks", "together", "zai", "glm", "ollama", "fallback", "verify",
                    "streaming", "sse",
                ],
            },
            SettingsPageSchema {
                id: "workspace",
                label: "Workspace & Policy",
                subtitle: "Set the workspace root, daily spend limit, and tool approval rules.",
                icon: "shield",
                keywords: &["workspace", "directory", "path", "budget", "usd", "cap", "policy", "autonomous", "balanced", "strict", "plan", "streaming"],
            },
            SettingsPageSchema {
                id: "notifications",
                label: "Notifications",
                subtitle: "Choose which agent, task, approval, and error toasts appear.",
                icon: "bell",
                keywords: &["toast", "toasts", "notification", "notifications", "alert", "alerts", "popup", "turn", "task", "thinking", "mute", "silence"],
            },
        ],
    },
    SettingsGroupSchema {
        id: "intelligence",
        label: "Intelligence & Economy",
        description: "Context density, token savings, autocomplete, and voice.",
        pages: &[
            SettingsPageSchema {
                id: "zmode",
                label: "ZMode",
                subtitle: "Balance response length, context compaction, and tool output trimming.",
                icon: "zap",
                keywords: &["zmode", "lite", "balanced", "high", "ultra", "concise", "prose", "clarity", "read-less", "context", "tokens"],
            },
            SettingsPageSchema {
                id: "economy",
                label: "Token Economy",
                subtitle: "Track token savings and control micro-skills, tool pruning, and minimalism checks.",
                icon: "gauge",
                keywords: &["economy", "micro-skills", "pruning", "roi", "loop", "guard", "minimalism", "filters", "savings", "audit"],
            },
            SettingsPageSchema {
                id: "autocomplete",
                label: "Autocomplete",
                subtitle: "Inline Tab suggestions from local history, workspace files, or a fast model.",
                icon: "sparkles",
                keywords: &["autocomplete", "ghost", "suggest", "zenkosuggest", "tab", "history", "phrase", "ngram", "hybrid", "prompt"],
            },
            SettingsPageSchema {
                id: "tts",
                label: "Text-to-Speech",
                subtitle: "Choose a local or cloud voice engine for reading replies aloud.",
                icon: "volume",
                keywords: &["tts", "speech", "voice", "read aloud", "kokoro", "candle", "edge", "sarvam", "deepgram", "audio", "speak"],
            },
            SettingsPageSchema {
                id: "stt",
                label: "Speech-to-Text",
                subtitle: "Configure microphone dictation using local Whisper, browser speech, or cloud APIs.",
                icon: "mic",
                keywords: &["stt", "mic", "microphone", "dictation", "whisper", "candle", "groq", "sarvam", "deepgram", "transcribe", "voice"],
            },
        ],
    },
    SettingsGroupSchema {
        id: "integrations",
        label: "Channels & Tools",
        description: "Telegram bot, web search backends, MCP servers, and LSP pool.",
        pages: &[
            SettingsPageSchema {
                id: "telegram",
                label: "Telegram",
                subtitle: "Connect a Telegram bot to message Zenko from your phone.",
                icon: "message",
                keywords: &["telegram", "bot", "token", "gateway", "24/7", "chat", "verify"],
            },
            SettingsPageSchema {
                id: "zsearch",
                label: "Web Search",
                subtitle: "Configure built-in metasearch, a local SearXNG URL, or optional Tavily and Brave keys.",
                icon: "globe",
                keywords: &["search", "zsearch", "searxng", "tavily", "brave", "duckduckgo", "cascade", "web", "ssrf"],
            },
            SettingsPageSchema {
                id: "mcp_lsp",
                label: "MCP & LSP",
                subtitle: "Connect external MCP tool servers and inspect active language servers.",
                icon: "plug",
                keywords: &["mcp", "stdio", "http", "tools", "lsp", "language", "server", "rust-analyzer", "pyright", "pool"],
            },
        ],
    },
    SettingsGroupSchema {
        id: "browser",
        label: "Browser",
        description: "Browser engine priority, memory limits, and visual overlay.",
        pages: &[
            SettingsPageSchema {
                id: "zbrowser_engine",
                label: "Browser Engine",
                subtitle: "Control browser backend order, memory limits, tabs, and allowed domains.",
                icon: "compass",
                keywords: &["browser", "zbrowser", "chromium", "chrome", "webkit", "cdp", "headless", "gui", "tabs", "ram", "proxy", "viewport", "domains"],
            },
            SettingsPageSchema {
                id: "zbrowser_overlay",
                label: "Overlay & Cursor",
                subtitle: "Style the browser border indicator, cursor, and page overlay.",
                icon: "sparkles",
                keywords: &["overlay", "beam", "aura", "cursor", "bibata", "floating", "hud", "chrome"],
            },
        ],
    },
];

pub const EXECUTION_POLICY_OPTIONS: &[StudioOption] = &[
    StudioOption { value: "autonomous", label: "Autonomous", hint: "Full self-directed execution (dangerous commands gated only when required)" },
    StudioOption { value: "balanced", label: "Balanced", hint: "Safe tools run freely; destructive or external actions request approval" },
    StudioOption { value: "strict", label: "Strict", hint: "Require explicit confirmation before any write, shell, or state mutation" },
    StudioOption { value: "plan", label: "Plan Only", hint: "Read-only research and planning without modifying files or running commands" },
];

pub const BROWSER_ENGINE_OPTIONS: &[StudioOption] = &[
    StudioOption { value: "auto", label: "Auto (Native WebKit -> Chromium CDP)", hint: "Use lightweight native ZBrowser with automatic Chromium CDP fallback" },
    StudioOption { value: "native", label: "Native ZBrowser (WebKitGTK)", hint: "Ultra-low-RAM embedded WebKitGTK window with theme-matched top bar" },
    StudioOption { value: "chromium", label: "Chromium CDP", hint: "System Chrome / Brave / Edge / Chromium driven over Chrome DevTools Protocol" },
];

pub const BROWSER_LAUNCH_MODE_OPTIONS: &[StudioOption] = &[
    StudioOption { value: "gui", label: "Visible Window (GUI)", hint: "Open a visible desktop browser window with live cursor and border aura" },
    StudioOption { value: "headless", label: "Headless Background", hint: "Run silently without opening a desktop window" },
];


mod tree;
pub use tree::{GLOBAL_THEME_SCHEMA, STUDIO_SCHEMA};
