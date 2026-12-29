use super::*;

const fn cards_ctrl(
    path: &'static str,
    label: &'static str,
    description: &'static str,
    options: &'static [StudioOption],
) -> StudioControl {
    StudioControl {
        path,
        label,
        description,
        kind: ControlKind::Cards,
        options,
        min: None,
        max: None,
        step: None,
        unit: "",
    }
}

const fn toggle_ctrl(
    path: &'static str,
    label: &'static str,
    description: &'static str,
) -> StudioControl {
    StudioControl {
        path,
        label,
        description,
        kind: ControlKind::Toggle,
        options: &[],
        min: None,
        max: None,
        step: None,
        unit: "",
    }
}

const fn text_ctrl(
    path: &'static str,
    label: &'static str,
    description: &'static str,
    placeholder: &'static str,
) -> StudioControl {
    StudioControl {
        path,
        label,
        description,
        kind: ControlKind::Text,
        options: &[],
        min: None,
        max: None,
        step: None,
        unit: placeholder,
    }
}

const fn surface_chrome(path: &'static str) -> StudioControl {
    StudioControl {
        path,
        label: "Border, Corner Radius & Background",
        description: "Customize this component's border, corner radius, and background independently.",
        kind: ControlKind::SurfaceChrome,
        options: &[],
        min: None,
        max: None,
        step: None,
        unit: "",
    }
}

const fn artifact_style_ctrl(path: &'static str, label: &'static str, description: &'static str) -> StudioControl {
    StudioControl {
        path,
        label,
        description,
        kind: ControlKind::Cards,
        options: OPT_ARTIFACT_DISPLAY_STYLE,
        min: None,
        max: None,
        step: None,
        unit: "",
    }
}

/// Declarative Global Theme typography & icon customization shared across all components.
pub const GLOBAL_THEME_SCHEMA: &[StudioSubComponent] = &[
    StudioSubComponent {
        id: "ui_typeface",
        group: "Global Typography",
        label: "UI Font & Scale",
        description: "Global interface typeface & root text scale inherited automatically by every component.",
        preview: "ui_typeface",
        controls: &[
            StudioControl {
                path: "typography.ui_font",
                label: "Global Interface Font",
                description: "Applied uniformly across chat prose, navigation, headings, and panels.",
                kind: ControlKind::Cards,
                options: OPT_UI_FONT,
                min: None,
                max: None,
                step: None,
                unit: "",
            },
            StudioControl {
                path: "typography.base_size_px",
                label: "Global Base Font Size",
                description: "Root text scale across the entire workspace.",
                kind: ControlKind::Range,
                options: &[],
                min: Some(12.0),
                max: Some(17.0),
                step: Some(1.0),
                unit: "px",
            },
        ],
    },
    StudioSubComponent {
        id: "mono_typeface",
        group: "Global Typography",
        label: "Code & Mono Font",
        description: "Global monospace font inherited by code blocks, diffs, terminal output, and telemetry.",
        preview: "mono_typeface",
        controls: &[StudioControl {
            path: "typography.mono_font",
            label: "Global Monospace Font",
            description: "Applied uniformly across all code, diffs, logs, and metadata.",
            kind: ControlKind::Cards,
            options: OPT_MONO_FONT,
            min: None,
            max: None,
            step: None,
            unit: "",
        }],
    },
    StudioSubComponent {
        id: "icon_families",
        group: "Global Icons",
        label: "Icon Family & Style",
        description: "Global icon family, fill style, stroke weight, and size shared across every component.",
        preview: "icon_families",
        controls: &[
            StudioControl {
                path: "icons.pack",
                label: "Icon Family",
                description: "Applies live across sidebar, dock, composer, chat page, and workspace views.",
                kind: ControlKind::Cards,
                options: OPT_ICON_PACK,
                min: None,
                max: None,
                step: None,
                unit: "",
            },
            StudioControl {
                path: "icons.style",
                label: "Icon Fill Style",
                description: "Outline, subtle duotone tint, or solid silhouette.",
                kind: ControlKind::Cards,
                options: OPT_ICON_STYLE,
                min: None,
                max: None,
                step: None,
                unit: "",
            },
            StudioControl {
                path: "icons.stroke_width",
                label: "Stroke Width",
                description: "Fine-tune vector stroke thickness.",
                kind: ControlKind::Range,
                options: &[],
                min: Some(1.1),
                max: Some(2.4),
                step: Some(0.1),
                unit: "px",
            },
            StudioControl {
                path: "icons.size_px",
                label: "Icon Size",
                description: "Default navigation and toolbar icon dimensions.",
                kind: ControlKind::Range,
                options: &[],
                min: Some(13.0),
                max: Some(21.0),
                step: Some(1.0),
                unit: "px",
            },
        ],
    },
    StudioSubComponent {
        id: "display_zoom",
        group: "Display & Zoom",
        label: "App & Chat Zoom",
        description: "Scale the entire Zenko Desktop / WebUI viewport (like browser 120% zoom) and fine-tune the Chat page scale independently.",
        preview: "display_zoom",
        controls: &[
            StudioControl {
                path: "layout.app_zoom_percent",
                label: "Total App Zoom",
                description: "Native WebView zoom in Zenko Desktop (or global viewport zoom in browsers). Tip: 120% matches browser 120% zoom; shortcuts Ctrl+= / Ctrl+- / Ctrl+0.",
                kind: ControlKind::Range,
                options: &[],
                min: Some(75.0),
                max: Some(150.0),
                step: Some(5.0),
                unit: "%",
            },
            StudioControl {
                path: "layout.chat_zoom_percent",
                label: "Chat Page Zoom",
                description: "Independent zoom scale for the Chat conversation messages, markdown prose, cards, and prompt composer.",
                kind: ControlKind::Range,
                options: &[],
                min: Some(80.0),
                max: Some(150.0),
                step: Some(5.0),
                unit: "%",
            },
        ],
    },
];

/// Declarative 6-domain hierarchical Appearance & Component Studio tree served via `/api/bootstrap`.
/// Enforces Zenko's strict design invariants:
/// - Theme colors, Global Fonts, and Global Icons live exclusively in Global Theme.
/// - Per-component structural styling (cards, borders, corners/radius, backgrounds) lives directly
///   on each component rather than forced globally.
pub const STUDIO_SCHEMA: &[StudioCategory] = &[
    // ─── 1. CHAT PAGE (FULL OFFICIAL CHATCN COMPONENT SUITE) ───────────────────
    StudioCategory {
        id: "chat_page",
        label: "Chat Page",
        description: "Complete official ChatCN component suite inheriting your global 60/30/10 theme & icon pack, with dedicated controls for Agent Working Modes, Borders, Corners, Backgrounds, Composer, Messages, Markdown, Specialized Tools, Planning, Agents, and Notices.",
        preview: "chatcn_mode_overview",
        sub_components: &[
            // ── Group 1: Agent Work Flow & Canvas ────────────────────────────
            StudioSubComponent {
                id: "chatcn_mode",
                group: "Agent Work Flow & Canvas",
                label: "Agent Working Mode",
                description: "Choose how Zenko renders live single-turn thinking, tool calls, context compaction, and final output.",
                preview: "chatcn_mode_overview",
                controls: &[
                    cards_ctrl(
                        "components.chat_page.chatcn_mode",
                        "Working Mode",
                        "Interleaved Trace (multi-phase tree-rail), Calm Live Status (single animated verb), or Vertical Stream (thinking -> live stream -> tools -> output).",
                        OPT_CHATCN_MODE,
                    ),
                    cards_ctrl(
                        "components.chat_page.vertical_stream_style",
                        "Vertical Stream Style",
                        "Choose Transitions.dev Reasoning Stream (default 5-line thoughts + 5-latest tools), BeUI Agent Activity, or classic Scrollable Viewport.",
                        OPT_VERTICAL_STREAM_STYLE,
                    ),
                    surface_chrome("components.chat_page.component_chrome.agent_work"),
                ],
            },
            StudioSubComponent {
                id: "chatcn_tree_rail",
                group: "Agent Work Flow & Canvas",
                label: "Agent Tree Rail & Steps",
                description: "Customize the connector rail (Curved, Hierarchy Line, AI Elements Chain of Thought, Straight, Dotted, Step Nodes), multi-step trace style, spacing density, icons, timings, and surface chrome.",
                preview: "chatcn_tree_rail",
                controls: &[
                    cards_ctrl(
                        "components.chat_page.agent_tree_rail_style",
                        "Tree Rail Connector",
                        "Curved elbows, hierarchy line, borderless AI Elements Chain of Thought, Dissolve Progress Steps, Check Timeline, Route Pulse, straight, dotted, step nodes, or borderless indent.",
                        OPT_AGENT_TREE_RAIL_STYLE,
                    ),
                    cards_ctrl(
                        "components.chat_page.agent_tree_rail_animation",
                        "Vertical Rail Animation",
                        "Add vertical Dissolve Progress, Check-Timeline Fill, Route Pulse Beacon, or Kinetic Step Pop animation across Curved Elbow, Hierarchy Line, AI Elements CoT & timeline rails.",
                        OPT_AGENT_TREE_RAIL_ANIMATION,
                    ),
                    cards_ctrl(
                        "components.chat_page.chatcn_trace_variant",
                        "Multi-Step Trace Style",
                        "Separated trace timeline & activity feed styles (ChatCN Trace/Group, shadcn Trace, Assistant-UI Timeline/Run Activity, KokonutUI, BeUI Activity, AI Elements CoT).",
                        OPT_CHATCN_TRACE_VARIANT,
                    ),
                    cards_ctrl(
                        "components.chat_page.agent_tree_rail_color_tone",
                        "Tree Rail Line Color",
                        "Choose a preset color tone or custom hex color for the vertical tree connector rail.",
                        OPT_TREE_RAIL_COLOR_TONE,
                    ),
                    cards_ctrl(
                        "components.chat_page.agent_tree_density",
                        "Row Spacing",
                        "Compact, balanced, or spacious vertical rhythm between thought and tool steps.",
                        OPT_AGENT_TREE_DENSITY,
                    ),
                    cards_ctrl(
                        "components.chat_page.chatcn_trace_density",
                        "Trace Row Density",
                        "Default comfortable spacing or compact high-density trace rows.",
                        OPT_CHATCN_TRACE_DENSITY,
                    ),
                    toggle_ctrl(
                        "components.chat_page.chatcn_trace_grouping",
                        "Group Multi-Step Traces",
                        "Wrap consecutive runs of 3+ tool calls in a collapsible summary group.",
                    ),
                    toggle_ctrl(
                        "components.chat_page.agent_tree_show_icons",
                        "Show Step Icons",
                        "Display brain, file, search, and terminal glyphs next to each tree row.",
                    ),
                    toggle_ctrl(
                        "components.chat_page.agent_tree_show_durations",
                        "Show Step Timings",
                        "Display per-thought and per-tool execution durations (e.g. 976ms, 1.3s).",
                    ),
                    surface_chrome("components.chat_page.component_chrome.agent_tree_rail"),
                ],
            },
            StudioSubComponent {
                id: "chatcn_worked_for",
                group: "Agent Work Flow & Canvas",
                label: "Worked For Summary",
                description: "Customize the collapsible 'Worked for 14s · ran 3 commands' disclosure shown above completed agent replies, including animated icon styles and custom prefix wording.",
                preview: "chatcn_worked_for",
                controls: &[
                    cards_ctrl(
                        "components.chat_page.worked_for_style",
                        "Summary Style",
                        "Minimal inline line or animated icon & motion styles.",
                        OPT_WORKED_FOR_STYLE,
                    ),
                    cards_ctrl(
                        "components.chat_page.worked_for_label_preset",
                        "Summary Wording",
                        "Choose the lead-in phrase replacing 'Worked for' (or pick Custom Word below).",
                        OPT_WORKED_FOR_LABEL_PRESET,
                    ),
                    text_ctrl(
                        "components.chat_page.worked_for_custom_label",
                        "Custom Worked-For Phrase",
                        "Used when Summary Wording is set to Custom Word (e.g. 'Synthesized in', 'Built in').",
                        "e.g. Synthesized in",
                    ),
                    toggle_ctrl(
                        "components.chat_page.worked_for_show_duration",
                        "Show Total Duration",
                        "Include total elapsed work time (e.g. 'Worked for 14s').",
                    ),
                    toggle_ctrl(
                        "components.chat_page.worked_for_show_summary",
                        "Show Action Breakdown",
                        "Include concise tool & compaction counts (e.g. 'ran 3 commands · compacted context').",
                    ),
                    toggle_ctrl(
                        "components.chat_page.worked_for_default_open",
                        "Expanded by Default",
                        "Keep completed steps expanded instead of auto-collapsing into the summary row.",
                    ),
                    surface_chrome("components.chat_page.component_chrome.worked_for"),
                ],
            },
            StudioSubComponent {
                id: "chatcn_worked_for_thoughts",
                group: "Agent Work Flow & Canvas",
                label: "Worked For: Thoughts Box",
                description: "Customize the nested collapsible 'Thoughts' box inside Worked For — container style, expanded scrollable Reasoning Stream style, border, corner radius & background.",
                preview: "chatcn_worked_for_thoughts",
                controls: &[
                    cards_ctrl(
                        "components.chat_page.worked_for_thoughts_style",
                        "Thoughts Box Style",
                        "Structured box, minimal line, compact pill, accent left rail, or subtle glass.",
                        OPT_WORKED_FOR_GROUP_STYLE,
                    ),
                    cards_ctrl(
                        "components.chat_page.chatcn_reasoning_stream_style",
                        "Expanded Thoughts Stream",
                        "Transitions.dev Reasoning Stream (default scrollable view), BeUI Agent Activity, AICSS Scrollable, Accent Rail, or Terminal Monologue.",
                        OPT_CHATCN_REASONING_STREAM_STYLE,
                    ),
                    surface_chrome("components.chat_page.component_chrome.worked_for_thoughts"),
                ],
            },
            StudioSubComponent {
                id: "chatcn_worked_for_activity",
                group: "Agent Work Flow & Canvas",
                label: "Worked For: Agent Activity Box",
                description: "Customize the nested collapsible 'Agent Activity' box header, custom label wording, and expanded tool header rows.",
                preview: "chatcn_worked_for_activity",
                controls: &[
                    cards_ctrl(
                        "components.chat_page.worked_for_activity_style",
                        "Agent Activity Box Header",
                        "Structured box, BeUI \"Ran N tools\", KokonutUI \"Used N tools\", ChatCN Trace Group, shadcn Trace, Assistant-UI Tool Timeline / Run Activity, minimal line, pill, accent rail, or glass.",
                        OPT_WORKED_FOR_ACTIVITY_STYLE,
                    ),
                    cards_ctrl(
                        "components.chat_page.agent_activity_label_preset",
                        "Activity Box Wording",
                        "Choose the title phrase replacing 'Agent Activity' (or set a Custom Word below).",
                        OPT_AGENT_ACTIVITY_LABEL_PRESET,
                    ),
                    text_ctrl(
                        "components.chat_page.agent_activity_custom_label",
                        "Custom Activity Label",
                        "Used when Activity Box Wording is set to Custom Word (e.g. 'Toolbelt', 'Run Log').",
                        "e.g. Toolbelt",
                    ),
                    cards_ctrl(
                        "components.chat_page.chatcn_tool_variant",
                        "Expanded Tool Header Style",
                        "Choose how individual clickable tool headers render inside the scrollable Agent Activity drawer.",
                        OPT_CHATCN_TOOL_VARIANT,
                    ),
                    surface_chrome("components.chat_page.component_chrome.worked_for_activity"),
                ],
            },
            StudioSubComponent {
                id: "chatcn_canvas_layout",
                group: "Agent Work Flow & Canvas",
                label: "Chat Canvas & Column",
                description: "Static architectural canvas texture and maximum conversation reading column width.",
                preview: "chatcn_canvas_layout",
                controls: &[
                    cards_ctrl(
                        "components.chat_page.background",
                        "Canvas Surface Texture",
                        "Subtle static architectural texture layered on the conversation canvas.",
                        OPT_CHAT_BACKGROUND,
                    ),
                    cards_ctrl(
                        "components.chat_page.content_width",
                        "Conversation Column Width",
                        "Maximum reading width of the Chat Page transcript (680px to Full 100% or Custom px).",
                        OPT_CONTENT_WIDTH,
                    ),
                    StudioControl {
                        path: "components.chat_page.chat_page_max_width_px",
                        label: "Custom Chat Page Width",
                        description: "Exact max width in pixels (640–1680px) applied when Conversation Column Width is set to Custom Max Width.",
                        kind: ControlKind::Range,
                        options: &[],
                        min: Some(640.0),
                        max: Some(1680.0),
                        step: Some(20.0),
                        unit: "px",
                    },
                ],
            },
            StudioSubComponent {
                id: "chatcn_background_skins",
                group: "Agent Work Flow & Canvas",
                label: "Chat Background Skins & Wallpaper",
                description: "19 React Bits & Breeze animated ambient background skins plus custom local image wallpaper with intensity, blur, readability scrim, and motion pace controls.",
                preview: "chatcn_background_skins",
                controls: &[
                    cards_ctrl(
                        "components.chat_page.background_skin",
                        "Animated Skin & Wallpaper",
                        "Choose from 13 React Bits generative skins, 6 Breeze atmospheric skins, or a Custom Image wallpaper behind the chat stream.",
                        OPT_CHAT_BACKGROUND_SKIN,
                    ),
                    text_ctrl(
                        "components.chat_page.background_image_url",
                        "Custom Background Image",
                        "Upload an image from your device or paste an image URL (used when Animated Skin & Wallpaper is set to Custom Image).",
                        "Upload below or paste https://…",
                    ),
                    StudioControl {
                        path: "components.chat_page.background_opacity",
                        label: "Skin / Image Intensity",
                        description: "Controls how prominently the animated skin or custom image shows through (5–100%).",
                        kind: ControlKind::Range,
                        options: &[],
                        min: Some(5.0),
                        max: Some(100.0),
                        step: Some(5.0),
                        unit: "%",
                    },
                    StudioControl {
                        path: "components.chat_page.background_blur_px",
                        label: "Background Image Blur",
                        description: "Soft Gaussian blur on custom background images so text stays razor-sharp (0–28px).",
                        kind: ControlKind::Range,
                        options: &[],
                        min: Some(0.0),
                        max: Some(28.0),
                        step: Some(2.0),
                        unit: "px",
                    },
                    StudioControl {
                        path: "components.chat_page.background_scrim",
                        label: "Readability Scrim",
                        description: "Theme-matched canvas veil layered over skins/images to preserve text contrast (0–85%).",
                        kind: ControlKind::Range,
                        options: &[],
                        min: Some(0.0),
                        max: Some(85.0),
                        step: Some(5.0),
                        unit: "%",
                    },
                    cards_ctrl(
                        "components.chat_page.background_motion_speed",
                        "Skin Motion Pace",
                        "Animation tempo for ambient background skins (automatically respects prefers-reduced-motion).",
                        OPT_BG_MOTION_SPEED,
                    ),
                ],
            },

            // ── Group 2: Messages & Conversation ─────────────────────────────
            StudioSubComponent {
                id: "chatcn_user_message",
                group: "Messages & Conversation",
                label: "User Message Bubble",
                description: "Independent visual style, border, corner radius, and background for outgoing user prompts.",
                preview: "chatcn_user_message",
                controls: &[
                    cards_ctrl(
                        "components.chat_page.user_bubble",
                        "User Bubble Style",
                        "Choose Soft Card, EaseUI Bubble, Rounded Pill, Directional Corner Tail, Offset Architectural Frame, or Chamfered Cut Corner.",
                        OPT_USER_BUBBLE,
                    ),
                    cards_ctrl(
                        "components.chat_page.turn_spacing",
                        "Turn Spacing",
                        "Vertical breathing room between user prompts and assistant replies.",
                        OPT_TURN_SPACING,
                    ),
                    surface_chrome("components.chat_page.component_chrome.user_message"),
                ],
            },
            StudioSubComponent {
                id: "chatcn_agent_message",
                group: "Messages & Conversation",
                label: "Agent Message Surface",
                description: "Independent surface layout, framing, border, corner radius, and background for Zenko assistant replies.",
                preview: "chatcn_agent_message",
                controls: &[
                    cards_ctrl(
                        "components.chat_page.agent_message_layout",
                        "Agent Surface Style",
                        "Flat editorial prose, subtle surface, hairline card, accent left rail, BeUI Message, or BeUI Bubble.",
                        OPT_AGENT_MESSAGE_LAYOUT,
                    ),
                    cards_ctrl(
                        "components.chat_page.chatcn_message_layout",
                        "Stream Alignment Rhythm",
                        "Auto (bubble user + flat assistant), flat stream, compact log, BeUI Message, or BeUI Bubble.",
                        OPT_CHATCN_MESSAGE_LAYOUT,
                    ),
                    surface_chrome("components.chat_page.component_chrome.agent_message"),
                ],
            },
            StudioSubComponent {
                id: "chatcn_agent_avatar",
                group: "Messages & Conversation",
                label: "Agent Avatar",
                description: "Customize Zenko's Fox emblem avatar, container frame, visibility, border, corner radius, and background independently.",
                preview: "chatcn_agent_avatar",
                controls: &[
                    toggle_ctrl(
                        "components.chat_page.show_agent_avatar",
                        "Show Agent Avatar",
                        "Display Zenko's avatar beside assistant messages in the conversation gutter.",
                    ),
                    cards_ctrl(
                        "motion.orb_style",
                        "Agent Avatar Style",
                        "Choose from 10 handcrafted Zenko Fox emblems, minimal square motif, or hide.",
                        OPT_ORB,
                    ),
                    cards_ctrl(
                        "components.chat_page.agent_avatar_frame",
                        "Agent Avatar Frame",
                        "Container shape & framing behind the Zenko agent avatar.",
                        OPT_AVATAR_FRAME,
                    ),
                    surface_chrome("components.chat_page.component_chrome.agent_avatar"),
                ],
            },
            StudioSubComponent {
                id: "chatcn_user_avatar",
                group: "Messages & Conversation",
                label: "User Avatar",
                description: "Customize your User profile avatar, container frame, visibility, border, corner radius, and background independently.",
                preview: "chatcn_user_avatar",
                controls: &[
                    toggle_ctrl(
                        "components.chat_page.show_user_avatar",
                        "Show User Avatar",
                        "Display your user avatar beside your prompts in the conversation gutter.",
                    ),
                    cards_ctrl(
                        "components.chat_page.user_avatar",
                        "User Avatar Style",
                        "Choose your human/profile icon, monogram initial, or hide.",
                        OPT_USER_AVATAR,
                    ),
                    cards_ctrl(
                        "components.chat_page.user_avatar_frame",
                        "User Avatar Frame",
                        "Container shape & framing behind your user avatar.",
                        OPT_AVATAR_FRAME,
                    ),
                    surface_chrome("components.chat_page.component_chrome.user_avatar"),
                ],
            },
            StudioSubComponent {
                id: "chatcn_turn_header",
                group: "Messages & Conversation",
                label: "Assistant Header & Model Badge",
                description: "Classic Zenko turn header rendered directly above Worked for — displays Zenko, the active model badge (e.g. MiniMax-M3.1-Flash), and optional timestamp.",
                preview: "chatcn_turn_header",
                controls: &[
                    toggle_ctrl(
                        "components.chat_page.show_assistant_header",
                        "Show Top Assistant Header",
                        "Show the classic Zenko + model badge row directly above Worked for on every assistant turn.",
                    ),
                    cards_ctrl(
                        "components.chat_page.turn_meta_model_position",
                        "Model Name Position",
                        "Place the active model name in the top header (default), bottom footer, both, or hide.",
                        OPT_TURN_META_MODEL_POSITION,
                    ),
                    cards_ctrl(
                        "components.chat_page.model_badge_style",
                        "Model Badge Style",
                        "Visual framing for the model badge inside the assistant header.",
                        OPT_MODEL_BADGE_STYLE,
                    ),
                    toggle_ctrl(
                        "components.chat_page.show_header_timestamp",
                        "Show Timestamp in Top Header",
                        "Display the turn clock timestamp beside the model badge in the top header.",
                    ),
                    toggle_ctrl(
                        "components.chat_page.chatcn_show_orchestrator_strip",
                        "Show Routing / Cache Badge (Standard · Cached)",
                        "Show or hide the internal model routing & prompt-cache stage pill (e.g. Standard · Cached / Boost) beside the model badge in the assistant header.",
                    ),
                    surface_chrome("components.chat_page.component_chrome.turn_header"),
                ],
            },
            StudioSubComponent {
                id: "chatcn_turn_meta",
                group: "Messages & Conversation",
                label: "Turn Telemetry & Metadata",
                description: "Show or hide any individual telemetry readout beneath assistant replies (tokens, cached tokens, USD cost, duration, and relative time).",
                preview: "chatcn_turn_meta",
                controls: &[
                    toggle_ctrl(
                        "components.chat_page.turn_meta_show_tokens",
                        "Show Token Count (56k tok)",
                        "Display total tokens processed during the turn.",
                    ),
                    toggle_ctrl(
                        "components.chat_page.turn_meta_show_cached",
                        "Show Cached Tokens (35k cached)",
                        "Display prompt cache hits alongside total tokens.",
                    ),
                    toggle_ctrl(
                        "components.chat_page.turn_meta_show_cost",
                        "Show Turn Cost ($0.0044)",
                        "Display estimated USD spend for the turn.",
                    ),
                    toggle_ctrl(
                        "components.chat_page.turn_meta_show_duration",
                        "Show Turn Duration (12.9 s)",
                        "Display total wall-clock latency for the turn.",
                    ),
                    toggle_ctrl(
                        "components.chat_page.turn_meta_show_timestamp",
                        "Show Relative Time (31m ago)",
                        "Display relative age timestamp in the turn footer.",
                    ),
                    cards_ctrl(
                        "components.chat_page.token_format",
                        "Token Number Format",
                        "Compact shorthand (56k), 1-decimal (56.2k), comma-grouped (56,210), or raw integer.",
                        OPT_TOKEN_FORMAT,
                    ),
                    surface_chrome("components.chat_page.component_chrome.turn_meta"),
                ],
            },
            StudioSubComponent {
                id: "chatcn_message_actions",
                group: "Messages & Conversation",
                label: "Message Actions",
                description: "Classic Zenko bottom turn footer with Copy, Regenerate, Citations, and token/cost telemetry.",
                preview: "chatcn_message_actions",
                controls: &[
                    cards_ctrl(
                        "components.chat_page.message_actions_style",
                        "Action Bar Style",
                        "Classic crisp Assistant-UI actions bar or minimal text actions.",
                        OPT_MESSAGE_ACTIONS_STYLE,
                    ),
                    toggle_ctrl(
                        "components.chat_page.chatcn_show_message_actions",
                        "Show Message Actions",
                        "Display copy, regenerate, and footer actions under conversation turns.",
                    ),
                    surface_chrome("components.chat_page.component_chrome.chatcn_message_actions"),
                ],
            },
            StudioSubComponent {
                id: "chatcn_read_aloud",
                group: "Messages & Conversation",
                label: "Read Aloud",
                description: "Seamless full-message output markdown reader with animated soundwave equalizer, speed cycle, and customizable trigger style.",
                preview: "chatcn_read_aloud",
                controls: &[
                    toggle_ctrl(
                        "components.chat_page.chatcn_show_read_aloud",
                        "Enable Read Aloud",
                        "Show the Read Aloud playback control in assistant message actions.",
                    ),
                    cards_ctrl(
                        "components.chat_page.chatcn_read_aloud_variant",
                        "Read Aloud Style",
                        "Compact icon button, capsule pill, live mini waveform, or quiet text trigger.",
                        OPT_READ_ALOUD_VARIANT,
                    ),
                    surface_chrome("components.chat_page.component_chrome.chatcn_read_aloud"),
                ],
            },
            StudioSubComponent {
                id: "chatcn_scroll_to_bottom",
                group: "Messages & Conversation",
                label: "Scroll To Bottom",
                description: "Floating jump-to-latest button with customizable button style, icon, horizontal placement (Left / Center / Right), border, radius & background.",
                preview: "chatcn_scroll_to_bottom",
                controls: &[
                    toggle_ctrl(
                        "components.chat_page.chatcn_show_scroll_to_bottom",
                        "Show Scroll To Bottom",
                        "Display the floating scroll-to-bottom button when reading older messages.",
                    ),
                    cards_ctrl(
                        "components.chat_page.scroll_to_bottom_style",
                        "Button Style",
                        "Floating Circle, Pill with Label, Frosted Glass, Accent Ring, Compact Square, or Elevated Drop.",
                        OPT_SCROLL_TO_BOTTOM_STYLE,
                    ),
                    cards_ctrl(
                        "components.chat_page.scroll_to_bottom_icon",
                        "Button Icon",
                        "Choose the directional icon rendered inside the scroll-to-bottom trigger.",
                        OPT_SCROLL_TO_BOTTOM_ICON,
                    ),
                    cards_ctrl(
                        "components.chat_page.scroll_to_bottom_position",
                        "Horizontal Placement",
                        "Anchor the jump-to-latest button in the Center, Left Side, or Right Side above the composer.",
                        OPT_SCROLL_TO_BOTTOM_POSITION,
                    ),
                    surface_chrome("components.chat_page.component_chrome.scroller"),
                ],
            },
            StudioSubComponent {
                id: "chatcn_scrollbar",
                group: "Messages & Conversation",
                label: "Chat Page Vertical Scrollbar",
                description: "Choose Chat Page vertical scrollbar style (including @beui/message-scroller), Left or Right edge placement, thickness, and scroll indicator.",
                preview: "chatcn_scrollbar",
                controls: &[
                    cards_ctrl(
                        "components.chat_page.chat_scrollbar_style",
                        "Vertical Scrollbar Style",
                        "Slim Accent, Slim Neutral, Ultra-Thin Ghost, or BeUI Message Scroller floating capsule rail.",
                        OPT_SCROLLBAR_STYLE,
                    ),
                    cards_ctrl(
                        "components.chat_page.chat_scrollbar_side",
                        "Vertical Scrollbar Side",
                        "Position the Chat Page vertical scrollbar on the Right Side or Left Side of the conversation viewport.",
                        OPT_CHAT_SCROLLBAR_SIDE,
                    ),
                    StudioControl {
                        path: "components.chat_page.chat_scrollbar_width_px",
                        label: "Scrollbar Width",
                        description: "Exact pixel thickness for the Chat Page vertical scrollbar (2px ultra-thin to 12px tactile).",
                        kind: ControlKind::Range,
                        options: &[],
                        min: Some(2.0),
                        max: Some(12.0),
                        step: Some(1.0),
                        unit: "px",
                    },
                    cards_ctrl(
                        "components.chat_page.chat_scroll_indicator",
                        "Scroll Boundary Effect",
                        "Optional HeroUI ScrollShadow, Skiper41 Progressive Blur, or edge progress indicators.",
                        OPT_SCROLL_INDICATOR,
                    ),
                    surface_chrome("components.chat_page.component_chrome.chatcn_scrollbar"),
                ],
            },
            StudioSubComponent {
                id: "chatcn_conversation_divider",
                group: "Messages & Conversation",
                label: "Conversation Divider",
                description: "Quiet date/session separators and unread boundaries between conversation turns.",
                preview: "chatcn_conversation_divider",
                controls: &[
                    toggle_ctrl(
                        "components.chat_page.chatcn_show_dividers",
                        "Show Day Dividers",
                        "Render date separators between turns and at the start of each conversation day.",
                    ),
                    cards_ctrl(
                        "components.chat_page.divider_style",
                        "Divider Style",
                        "Classic hairline, ChatCN conversation divider, pill badge, dotted editorial, or accent hairline.",
                        OPT_DIVIDER_STYLE,
                    ),
                    surface_chrome("components.chat_page.component_chrome.chatcn_conversation_divider"),
                ],
            },
            StudioSubComponent {
                id: "chatcn_checkpoint",
                group: "Messages & Conversation",
                label: "Checkpoint",
                description: "Inline workspace restore point marker allowing safe code/chat rewind from any turn.",
                preview: "chatcn_checkpoint",
                controls: &[
                    toggle_ctrl(
                        "components.chat_page.chatcn_show_checkpoints",
                        "Show Workspace Checkpoints",
                        "Render Checkpoint restore controls on turns with saved workspace snapshots.",
                    ),
                    cards_ctrl(
                        "components.chat_page.chatcn_checkpoint_variant",
                        "Checkpoint Style",
                        "ChatCN Checkpoint with file diffs or shadcn/ui AI Elements Checkpoint bookmark bar.",
                        OPT_CHATCN_CHECKPOINT_VARIANT,
                    ),
                    surface_chrome("components.chat_page.component_chrome.chatcn_checkpoint"),
                ],
            },
            StudioSubComponent {
                id: "chatcn_empty_state",
                group: "Messages & Conversation",
                label: "Empty State Greeting",
                description: "New chat greeting text, time-of-day awareness, personal name greeting, alignment, and ambient glow (editable by you or Zenko).",
                preview: "chatcn_empty_state",
                controls: &[
                    cards_ctrl(
                        "components.chat_page.empty_greeting_mode",
                        "Greeting Style",
                        "Time-aware, AI Persona & User Adaptive (reads USER.md, SOUL.md & recent work), Welcome back, Minimal focus, or Custom text.",
                        OPT_EMPTY_GREETING_MODE,
                    ),
                    cards_ctrl(
                        "components.chat_page.empty_greeting_animation",
                        "Greeting Text Animation",
                        "Kinetic Breeze entrance animation for the welcome headline (Shapeshift, Swarm, Blur Reveal, Blueprint, Resolve, Roll Reveal, Typewriter, or Static).",
                        OPT_EMPTY_GREETING_ANIMATION,
                    ),
                    cards_ctrl(
                        "components.chat_page.empty_subtitle_variant",
                        "Subtitle Style",
                        "Customize the tagline beneath the greeting: Classic Muted, AI Persona Brief, Minimal Mono, Status Capsule, Editorial Whisper, Cycling Hints, or Hidden.",
                        OPT_EMPTY_SUBTITLE_VARIANT,
                    ),
                    toggle_ctrl(
                        "components.chat_page.empty_greeting_allow_agent",
                        "Allow AI Agent to Personalize Greeting",
                        "Permit Zenko's agent (`chat_greeting` tool) to tailor the welcome headline and subtitle from your USER.md profile, active persona (SOUL.md), and recent work.",
                    ),
                    toggle_ctrl(
                        "components.chat_page.empty_greeting_show_name",
                        "Include Your Name",
                        "Append your display name to time-aware and welcome greetings (e.g. 'Good evening, Aswin').",
                    ),
                    text_ctrl(
                        "components.chat_page.empty_greeting_name",
                        "Your Display Name",
                        "Name inserted into personalized greetings and `{name}` placeholders.",
                        "e.g. Aswin",
                    ),
                    text_ctrl(
                        "components.chat_page.empty_greeting_title",
                        "Custom Greeting Headline",
                        "Used in Custom Text mode (supports `{name}` and `{time_greeting}` placeholders).",
                        "e.g. {time_greeting}, {name}",
                    ),
                    text_ctrl(
                        "components.chat_page.empty_greeting_subtitle",
                        "Custom Greeting Subtitle",
                        "Optional custom subheading shown beneath the greeting (leave empty for default).",
                        "Ask Zenko anything — code, debug, research, or orchestrate tasks.",
                    ),
                    cards_ctrl(
                        "components.chat_page.chatcn_empty_state_align",
                        "Empty Screen Alignment",
                        "Optically centered greeting + composer or top-aligned start.",
                        OPT_CHATCN_EMPTY_ALIGN,
                    ),
                    toggle_ctrl(
                        "components.chat_page.welcome_show_glow",
                        "Show Ambient Welcome Glow",
                        "Render a subtle theme-accent ambient glow behind the empty chat greeting.",
                    ),
                    surface_chrome("components.chat_page.component_chrome.chatcn_empty_state"),
                ],
            },
            StudioSubComponent {
                id: "chatcn_suggestions",
                group: "Messages & Conversation",
                label: "Starter Suggestions",
                description: "Context-aware resume starters (continue last chat, project, or research) and starter chip styles shown on new chats.",
                preview: "chatcn_suggestions",
                controls: &[
                    cards_ctrl(
                        "components.chat_page.starter_suggestions_mode",
                        "Suggestion Source",
                        "Smart Resume dynamically surfaces your last chat, recent project & last research; Workspace Actions shows fixed starters.",
                        OPT_STARTER_SUGGESTIONS_MODE,
                    ),
                    cards_ctrl(
                        "components.chat_page.chatcn_suggestions_variant",
                        "Suggestions Style",
                        "Compact pills, hairline rows, 2-column starter cards, or AI Elements capsule suggestions.",
                        OPT_CHATCN_SUGGESTIONS_VARIANT,
                    ),
                    surface_chrome("components.chat_page.component_chrome.chatcn_suggestions"),
                ],
            },

            // ── Group 3: Composer & Input Controls ───────────────────────────
            StudioSubComponent {
                id: "chatcn_prompt_input",
                group: "Composer & Controls",
                label: "Prompt Input Shell",
                description: "Outer prompt box container layout, width, border, corner radius, and background — independent from the Active Rim Loader and inner toolbar controls.",
                preview: "chatcn_prompt_input",
                controls: &[
                    cards_ctrl(
                        "components.chat_page.chatcn_composer_width",
                        "Prompt Box Width",
                        "Compact (680px), classic Balanced default (780px), Wide (920px), or Match Chat Width.",
                        OPT_CHATCN_COMPOSER_WIDTH,
                    ),
                    cards_ctrl(
                        "components.chat_page.chatcn_composer_variant",
                        "Composer Variant",
                        "Default card, Floating, Minimal, Hero, FabricKit Minimal + More Menu, BeUI Prompt Input, UIStacks Docked, Tweenly AI Input, or EasyUI Prompt Input.",
                        OPT_CHATCN_COMPOSER_VARIANT,
                    ),
                    cards_ctrl(
                        "components.chat_page.composer_backdrop_style",
                        "All-Around Blur + Shadow (Edges & Corners)",
                        "Seamless 360° feathered backdrop blur and ambient elevation shadow wrapping all 4 edges and all 4 rounded corners of the sticky chat input box.",
                        OPT_COMPOSER_BACKDROP_STYLE,
                    ),
                    StudioControl {
                        path: "components.chat_page.composer_backdrop_blur_px",
                        label: "All-Around Blur Radius",
                        description: "Backdrop blur intensity (0–28px) feathered smoothly around every edge and corner of the floating composer.",
                        kind: ControlKind::Range,
                        options: &[],
                        min: Some(0.0),
                        max: Some(28.0),
                        step: Some(2.0),
                        unit: "px",
                    },
                    toggle_ctrl(
                        "components.chat_page.composer_backdrop_shadow",
                        "All-Around Elevation Shadow",
                        "Render continuous ambient elevation shadow across all 4 edges and corners separating the composer from scrolling chat text.",
                    ),
                    StudioControl {
                        path: "components.chat_page.composer_backdrop_shadow_density",
                        label: "Shadow Density",
                        description: "Ambient halo and elevation shadow density (0% off, 100% balanced default, 200% deep theme-adaptive shadow).",
                        kind: ControlKind::Range,
                        options: &[],
                        min: Some(0.0),
                        max: Some(200.0),
                        step: Some(10.0),
                        unit: "%",
                    },
                    StudioControl {
                        path: "components.chat_page.composer_backdrop_top_height_px",
                        label: "Top Blur & Shadow Height",
                        description: "Vertical reach of the frosted blur and elevation shadow above the Prompt Input Shell (8px ultra-tight to 72px deep feather, 22px balanced default).",
                        kind: ControlKind::Range,
                        options: &[],
                        min: Some(8.0),
                        max: Some(72.0),
                        step: Some(2.0),
                        unit: "px",
                    },
                    surface_chrome("components.chat_page.component_chrome.prompt_input"),
                ],
            },
            // ── Group 3b: Prompt Input Shell Drawer (All 7 Docked Panels) ────
            StudioSubComponent {
                id: "composer_action_drawer",
                group: "Prompt Input Shell Drawer",
                label: "Drawer Shell & Multi-Slot",
                description: "Shared docked drawer tucked flush above the Prompt Input Shell — hidden when idle, automatically preempts with compact switcher pills when 2+ panels are active.",
                preview: "composer_action_drawer",
                controls: &[
                    cards_ctrl(
                        "components.chat_page.composer_drawer_animation",
                        "Open / Close Transition",
                        "Smooth height & surface choreography when the drawer opens, closes, or switches panels — inherits Chat Box UI menu transitions by default.",
                        OPT_DRAWER_ANIMATION,
                    ),
                    cards_ctrl(
                        "components.chat_page.composer_drawer_switcher_style",
                        "Multi-Slot Badge Style",
                        "Customize how multi-slot header tabs & badges (Approval, Queue, Tasks, Workers) render — ghost labels, underline tabs, soft pills, accent tint, outline, or segmented track.",
                        OPT_DRAWER_SWITCHER_STYLE,
                    ),
                    toggle_ctrl(
                        "components.chat_page.composer_drawer_header_divider",
                        "Header Divider Line",
                        "Show a subtle 1px hairline separating the drawer header from the panel body (OFF for a seamless lineless drawer).",
                    ),
                    toggle_ctrl(
                        "components.chat_page.composer_drawer_auto_expand_blocking",
                        "Auto-Expand Blocking Prompts",
                        "Automatically expand & focus the drawer when Zenko requests a tool approval or clarification, then restore your prior collapse state once resolved.",
                    ),
                    toggle_ctrl(
                        "components.chat_page.composer_drawer_show_switcher",
                        "Show Multi-Slot Switcher Badges",
                        "When 2+ panels are active (e.g. Approval + Tasks), show compact header tabs to peek between them without stacking drawers.",
                    ),
                    surface_chrome("components.chat_page.component_chrome.composer_drawer"),
                ],
            },
            StudioSubComponent {
                id: "chatcn_approval",
                group: "Prompt Input Shell Drawer",
                label: "Tool Approvals",
                description: "Minimal icon-first permission prompt docked above the input whenever Zenko requests approval to execute a tool.",
                preview: "chatcn_approval",
                controls: &[
                    cards_ctrl(
                        "components.chat_page.approval_style",
                        "Approval Drawer Variant",
                        "Choose minimal icon bar, hairline args, hold-to-allow guard, keyboard keycaps (Y/A/N), or compact mono strip.",
                        OPT_APPROVAL_STYLE_CHATCN,
                    ),
                    cards_ctrl(
                        "components.chat_page.composer_drawer_button_shape",
                        "Button Shape",
                        "Corner geometry for Allow, Always, Deny & all drawer action buttons.",
                        OPT_DRAWER_BUTTON_SHAPE,
                    ),
                    cards_ctrl(
                        "components.chat_page.composer_drawer_button_style",
                        "Button Style",
                        "Surface treatment for primary & secondary drawer action buttons.",
                        OPT_DRAWER_BUTTON_STYLE,
                    ),
                    cards_ctrl(
                        "components.chat_page.composer_drawer_button_size",
                        "Button Size",
                        "Compact, balanced, or comfortable density for drawer buttons.",
                        OPT_DRAWER_BUTTON_SIZE,
                    ),
                ],
            },
            StudioSubComponent {
                id: "chatcn_questionnaire",
                group: "Prompt Input Shell Drawer",
                label: "Clarifications (ask_user)",
                description: "Minimal icon-first choices, multi-step flows, forms, recommendations & feedback docked above the input.",
                preview: "chatcn_questionnaire",
                controls: &[
                    cards_ctrl(
                        "components.chat_page.chatcn_questionnaire_variant",
                        "Clarification Drawer Variant",
                        "Choose minimal hairline+icons, choice icon pills, accent rail, mono prompt, detailed icon rows, or stepped pills.",
                        OPT_CHATCN_QUESTIONNAIRE_VARIANT,
                    ),
                    cards_ctrl(
                        "components.chat_page.composer_drawer_button_shape",
                        "Button & Pill Shape",
                        "Corner geometry for choice pills and Confirm / Next / Back buttons.",
                        OPT_DRAWER_BUTTON_SHAPE,
                    ),
                    cards_ctrl(
                        "components.chat_page.composer_drawer_button_style",
                        "Button Style",
                        "Surface treatment for Confirm, Next & choice pill active states.",
                        OPT_DRAWER_BUTTON_STYLE,
                    ),
                    cards_ctrl(
                        "components.chat_page.composer_drawer_button_size",
                        "Button Size",
                        "Compact, balanced, or comfortable density for drawer buttons.",
                        OPT_DRAWER_BUTTON_SIZE,
                    ),
                ],
            },
            StudioSubComponent {
                id: "chatcn_error_state",
                group: "Prompt Input Shell Drawer",
                label: "Turn Recovery & Stopped Run",
                description: "Minimal icon-first provider error, 429 rate-limit countdown & paused-generation recovery docked above the input.",
                preview: "chatcn_error_state",
                controls: &[
                    cards_ctrl(
                        "components.chat_page.chatcn_error_state_variant",
                        "Recovery Drawer Variant",
                        "Choose minimal icon bar, expandable log + copy, quiet inline strip, or accent rail bar.",
                        OPT_CHATCN_ERROR_STATE_VARIANT,
                    ),
                    cards_ctrl(
                        "components.chat_page.composer_drawer_button_shape",
                        "Button Shape",
                        "Corner geometry for Retry, Continue, Copy & Dismiss buttons.",
                        OPT_DRAWER_BUTTON_SHAPE,
                    ),
                    cards_ctrl(
                        "components.chat_page.composer_drawer_button_style",
                        "Button Style",
                        "Surface treatment for Retry & Continue recovery buttons.",
                        OPT_DRAWER_BUTTON_STYLE,
                    ),
                    cards_ctrl(
                        "components.chat_page.composer_drawer_button_size",
                        "Button Size",
                        "Compact, balanced, or comfortable density for drawer buttons.",
                        OPT_DRAWER_BUTTON_SIZE,
                    ),
                ],
            },
            StudioSubComponent {
                id: "composer_plan_gate",
                group: "Prompt Input Shell Drawer",
                label: "Plan Mode Gate",
                description: "Minimal icon-first Plan Mode approval bar (Approve & Run / Exit) docked above the input while read-only planning is active.",
                preview: "composer_plan_gate",
                controls: &[
                    cards_ctrl(
                        "components.chat_page.mode_float_menu_style",
                        "Plan Gate Drawer Variant",
                        "Choose minimal icon bar, status icon chips, compact mono strip, or accent rail gate.",
                        OPT_PLAN_GATE_DRAWER_STYLE,
                    ),
                    cards_ctrl(
                        "components.chat_page.composer_drawer_button_shape",
                        "Button Shape",
                        "Corner geometry for Approve & Run and Exit buttons.",
                        OPT_DRAWER_BUTTON_SHAPE,
                    ),
                    cards_ctrl(
                        "components.chat_page.composer_drawer_button_style",
                        "Button Style",
                        "Surface treatment for Plan Gate action buttons.",
                        OPT_DRAWER_BUTTON_STYLE,
                    ),
                    cards_ctrl(
                        "components.chat_page.composer_drawer_button_size",
                        "Button Size",
                        "Compact, balanced, or comfortable density for drawer buttons.",
                        OPT_DRAWER_BUTTON_SIZE,
                    ),
                ],
            },
            StudioSubComponent {
                id: "composer_queue_branch",
                group: "Prompt Input Shell Drawer",
                label: "Queued Prompts & Branch",
                description: "Minimal icon-first queued follow-ups (Steer / Remove) and branch-edit indicator docked above the input.",
                preview: "composer_queue_branch",
                controls: &[
                    cards_ctrl(
                        "components.chat_page.composer_queue_style",
                        "Queue & Branch Drawer Variant",
                        "Choose minimal icon rows, compact icon pills, mono stack + icons, or next-up single line.",
                        OPT_COMPOSER_QUEUE_STYLE,
                    ),
                    cards_ctrl(
                        "components.chat_page.composer_drawer_button_shape",
                        "Button Shape",
                        "Corner geometry for Steer, Cancel & Remove controls.",
                        OPT_DRAWER_BUTTON_SHAPE,
                    ),
                    cards_ctrl(
                        "components.chat_page.composer_drawer_button_style",
                        "Button Style",
                        "Surface treatment for Steer & Cancel controls.",
                        OPT_DRAWER_BUTTON_STYLE,
                    ),
                    cards_ctrl(
                        "components.chat_page.composer_drawer_button_size",
                        "Button Size",
                        "Compact, balanced, or comfortable density for drawer buttons.",
                        OPT_DRAWER_BUTTON_SIZE,
                    ),
                ],
            },
            StudioSubComponent {
                id: "chatcn_subagent",
                group: "Prompt Input Shell Drawer",
                label: "Active Workers & Subagents",
                description: "Minimal icon-first running subagents & background jobs with live timers, Inspect & Stop icons docked above the input.",
                preview: "chatcn_subagent",
                controls: &[
                    toggle_ctrl(
                        "components.chat_page.chatcn_show_subagents",
                        "Show Active Workers in Drawer",
                        "Surface running delegated subagents & background jobs inside the docked composer drawer.",
                    ),
                    cards_ctrl(
                        "components.chat_page.chatcn_subagent_variant",
                        "Workers Drawer Variant",
                        "Choose minimal icon rows, hairline progress, accent rail rows, or compact icon pills.",
                        OPT_CHATCN_SUBAGENT_VARIANT,
                    ),
                    cards_ctrl(
                        "components.chat_page.composer_drawer_button_shape",
                        "Button Shape",
                        "Corner geometry for Inspect & Stop worker buttons.",
                        OPT_DRAWER_BUTTON_SHAPE,
                    ),
                    cards_ctrl(
                        "components.chat_page.composer_drawer_button_size",
                        "Button Size",
                        "Compact, balanced, or comfortable density for worker action icons.",
                        OPT_DRAWER_BUTTON_SIZE,
                    ),
                ],
            },
            StudioSubComponent {
                id: "chatcn_todo_list",
                group: "Prompt Input Shell Drawer",
                label: "Session Todos",
                description: "Minimal sticky sliding task stack tucked flush above the chat input — auto-hides completed tasks and disappears once all tasks finish.",
                preview: "chatcn_todo_list",
                controls: &[
                    cards_ctrl(
                        "components.chat_page.task_list_style",
                        "Todo Drawer Style",
                        "Choose minimal rings/checklist styles OR BeUI, OriginUI, Assistant-UI, Microkit, or KokonutUI task rows inside the drawer.",
                        OPT_TODO_STYLE_CHATCN,
                    ),
                    StudioControl {
                        path: "components.chat_page.todo_drawer_max_rows",
                        label: "Visible Stack Lines",
                        description: "Number of active/upcoming todo lines visible at once in the docked composer drawer (default 4).",
                        kind: ControlKind::Range,
                        options: &[],
                        min: Some(2.0),
                        max: Some(6.0),
                        step: Some(1.0),
                        unit: " rows",
                    },
                    toggle_ctrl(
                        "components.chat_page.todo_drawer_auto_hide_done",
                        "Slide Up & Hide Completed Todos",
                        "As each todo completes, smoothly move it up out of the visible stack so upcoming items rise into view (click the done counter pill anytime to peek).",
                    ),
                    toggle_ctrl(
                        "components.chat_page.chatcn_show_todo_list",
                        "Show Docked Todo Drawer",
                        "Automatically open the sticky task drawer above the chat input box whenever the agent creates todos.",
                    ),
                    cards_ctrl(
                        "components.chat_page.composer_drawer_button_shape",
                        "Header Pill Button Shape",
                        "Corner geometry for the done-counter peek button & switcher tabs.",
                        OPT_DRAWER_BUTTON_SHAPE,
                    ),
                ],
            },
            StudioSubComponent {
                id: "composer_focus_effect",
                group: "Composer & Controls",
                label: "Composer Focus Effect",
                description: "Dedicated focus border, glow halo, orbiting rim loader beams, and corner bracket animations when the chat input box is active.",
                preview: "composer_focus_effect",
                controls: &[
                    cards_ctrl(
                        "components.chat_page.composer_focus_style",
                        "Focus Animation & Rim Effect",
                        "Choose how the chat input box responds when focused — includes classic focus rings plus all Active Rim Loader animations (BoardUI Orbit, BorderBeam, Conic Prism Sweep, Dual Comets, Breathing Rim Halo, Marching Dashes, Top Laser Bar).",
                        OPT_COMPOSER_FOCUS_STYLE,
                    ),
                    cards_ctrl(
                        "components.chat_page.composer_focus_color",
                        "Focus Color & Rim Palette",
                        "Inherit active theme accent, neutral ink, curated refraction spectrum, or custom primary & secondary hex colors on focus.",
                        OPT_COMPOSER_FOCUS_COLOR,
                    ),
                    cards_ctrl(
                        "components.chat_page.composer_focus_speed",
                        "Orbit / Sweep Speed",
                        "Animation cadence for animated rim & orbiting focus effects.",
                        OPT_LOADER_SPEED,
                    ),
                    toggle_ctrl(
                        "components.chat_page.composer_focus_gradient",
                        "Multi-Color Gradient Spectrum",
                        "Enable multi-stop gradient colors along animated focus rims; turn OFF for a crisp single-color rim beam.",
                    ),
                    toggle_ctrl(
                        "components.chat_page.composer_focus_glow",
                        "Neon Bloom & Glow Halo",
                        "Enable soft neon bloom & outer glow on focus; turn OFF for a crisp hairline rim.",
                    ),
                    StudioControl {
                        path: "components.chat_page.composer_focus_width_px",
                        label: "Focus Border Thickness",
                        description: "Exact pixel thickness (1px–3px) of the focused chat input border & bracket lines.",
                        kind: ControlKind::Range,
                        options: &[],
                        min: Some(1.0),
                        max: Some(3.0),
                        step: Some(0.5),
                        unit: "px",
                    },
                    cards_ctrl(
                        "components.chat_page.composer_focus_intensity",
                        "Focus Glow Intensity",
                        "Control how subtle, balanced, or vivid the focus border & ambient glow appear.",
                        OPT_COMPOSER_FOCUS_INTENSITY,
                    ),
                    surface_chrome("components.chat_page.component_chrome.composer_focus_effect"),
                ],
            },
            StudioSubComponent {
                id: "composer_rim_loader",
                group: "Composer & Controls",
                label: "Active Rim Loader",
                description: "Dedicated animated perimeter loader wrapping the prompt composer while the agent works — 8 styles, custom rim colors, cadence, and glow strength.",
                preview: "composer_rim_loader",
                controls: &[
                    cards_ctrl(
                        "components.chat_page.composer_loader_style",
                        "Rim Loader Style",
                        "BoardUI Iridescent Orbit, Libraries.dev BorderBeam, Conic Prism Sweep, Dual Orbital Comets, Breathing Rim Halo, Marching Dashes, Top Rim Laser Bar, or Off.",
                        OPT_COMPOSER_LOADER_STYLE,
                    ),
                    cards_ctrl(
                        "components.chat_page.composer_loader_color_tone",
                        "Rim Color Palette",
                        "Inherit active theme accent, pick a curated refraction spectrum, or define custom primary & secondary hex colors.",
                        OPT_COMPOSER_LOADER_COLOR_TONE,
                    ),
                    cards_ctrl(
                        "components.chat_page.composer_loader_speed",
                        "Orbit / Sweep Speed",
                        "Animation cadence of the active rim loader while Zenko executes.",
                        OPT_LOADER_SPEED,
                    ),
                    toggle_ctrl(
                        "components.chat_page.composer_loader_gradient",
                        "Multi-Color Gradient Spectrum",
                        "Enable multi-stop gradient colors along the rim; turn OFF for a crisp solid single-color rim beam.",
                    ),
                    toggle_ctrl(
                        "components.chat_page.composer_loader_glow",
                        "Neon Bloom & Glow Halo",
                        "Enable soft neon bloom & blur glow; turn OFF for a razor-sharp borderless-glow hairline rim.",
                    ),
                    StudioControl {
                        path: "components.chat_page.composer_loader_strength",
                        label: "Rim Opacity / Intensity",
                        description: "Opacity and strength of the active rim effect.",
                        kind: ControlKind::Range,
                        options: &[],
                        min: Some(0.2),
                        max: Some(1.0),
                        step: Some(0.05),
                        unit: "",
                    },
                    surface_chrome("components.chat_page.component_chrome.composer_rim_loader"),
                ],
            },
            StudioSubComponent {
                id: "chatcn_composer_cursor",
                group: "Composer & Controls",
                label: "Cursor & Input Animation",
                description: "Customize the chat input caret style (Skiper106 smooth spring caret, terminal block, underline, beam pulse, or native), spring physics, and typing/focus animations.",
                preview: "chatcn_composer_cursor",
                controls: &[
                    cards_ctrl(
                        "components.chat_page.composer_cursor_style",
                        "Cursor / Caret Style",
                        "Skiper106 physics-sprung smooth caret, block glide, underline glide, pulsing beam, or native system caret.",
                        OPT_COMPOSER_CURSOR_STYLE,
                    ),
                    cards_ctrl(
                        "components.chat_page.composer_cursor_speed",
                        "Cursor Spring Physics",
                        "Tune caret glide responsiveness between Snappy, Smooth (Skiper106), and Elastic.",
                        OPT_COMPOSER_CURSOR_SPEED,
                    ),
                    cards_ctrl(
                        "components.chat_page.composer_input_animation",
                        "Input Focus & Keystroke Animation",
                        "Skiper106 focus ring, keystroke bottom bloom, placeholder glide, or clean instant.",
                        OPT_COMPOSER_INPUT_ANIMATION,
                    ),
                    surface_chrome("components.chat_page.component_chrome.composer_cursor"),
                ],
            },
            StudioSubComponent {
                id: "composer_autocomplete",
                group: "Composer & Controls",
                label: "Ghost-Text Autocomplete",
                description: "Inline ZenkoSuggest ghost text inside the chat composer (Tab accepts full, → / Alt+→ accepts word-by-word) with style, opacity, keycap badge, and independent border, radius & background.",
                preview: "composer_autocomplete",
                controls: &[
                    toggle_ctrl(
                        "components.chat_page.composer_autocomplete_enabled",
                        "Enable Inline Ghost Text",
                        "Show live ZenkoSuggest inline ghost-text completions while typing in the chat box.",
                    ),
                    cards_ctrl(
                        "components.chat_page.composer_autocomplete_style",
                        "Ghost Text Style",
                        "Muted Ghost, Italic Whisper, Accent Tint, Shimmer Sweep, or Dashed Underline.",
                        OPT_COMPOSER_AUTOCOMPLETE_STYLE,
                    ),
                    StudioControl {
                        path: "components.chat_page.composer_autocomplete_opacity",
                        label: "Ghost Text Opacity",
                        description: "Fine-tune visual contrast of inline ghost-text completions (25%–80%).",
                        kind: ControlKind::Range,
                        options: &[],
                        min: Some(25.0),
                        max: Some(80.0),
                        step: Some(5.0),
                        unit: "%",
                    },
                    cards_ctrl(
                        "components.chat_page.composer_autocomplete_hint",
                        "Accept Keycap Badge",
                        "Choose the trailing hint badge (`Tab`, `→`, `Tab · Source`, or Hidden).",
                        OPT_COMPOSER_AUTOCOMPLETE_HINT,
                    ),
                    surface_chrome("components.chat_page.component_chrome.composer_autocomplete"),
                ],
            },
            StudioSubComponent {
                id: "prompt_attach_btn",
                group: "Composer & Controls",
                label: "Attach / Context Trigger",
                description: "File, image & @context attachment trigger button inside the composer toolbar.",
                preview: "prompt_attach_btn",
                controls: &[
                    toggle_ctrl(
                        "components.chat_page.chatcn_show_attach_button",
                        "Show Attach Button",
                        "Display the context attachment popover trigger inside the prompt bar.",
                    ),
                    cards_ctrl(
                        "components.chat_page.prompt_attach_icon",
                        "Trigger Icon",
                        "Pick Paperclip, Plus (+), Folder Plus, Upload Arrow, @ Context, or File Plus.",
                        OPT_PROMPT_ATTACH_ICON,
                    ),
                    cards_ctrl(
                        "components.chat_page.prompt_attach_variant",
                        "Attach Button Frame",
                        "Ghost icon, Accent soft circle, Soft surface square, or Hairline circle.",
                        OPT_PROMPT_ATTACH_VARIANT,
                    ),
                    surface_chrome("components.chat_page.component_chrome.prompt_attach"),
                ],
            },
            StudioSubComponent {
                id: "prompt_attach_menu",
                group: "Composer & Controls",
                label: "Attachment Menu",
                description: "Popover menu opened from the composer attach button — pick Minimal + Icons, Workspace Workbench, Compact Icon Rail, Command Palette Sheet, or Tactile Action Cards, toggle sections, and style its surface.",
                preview: "prompt_attach_menu",
                controls: &[
                    cards_ctrl(
                        "components.chat_page.prompt_attach_menu_style",
                        "Attachment Menu Style",
                        "Choose Minimal + Icons, Workspace Workbench, Compact Icon Rail, Command Palette Sheet, or Tactile Action Cards.",
                        OPT_PROMPT_ATTACH_MENU_STYLE,
                    ),
                    toggle_ctrl(
                        "components.chat_page.prompt_attach_menu_show_uploads",
                        "Show Upload Actions",
                        "Display Upload files and Upload folder actions inside the attachment menu.",
                    ),
                    toggle_ctrl(
                        "components.chat_page.prompt_attach_menu_show_workspace",
                        "Show Workspace Browser",
                        "Display live workspace file & folder search inside the attachment menu.",
                    ),
                    toggle_ctrl(
                        "components.chat_page.prompt_attach_menu_show_context",
                        "Show @Context Mentions",
                        "Display quick @workspace, @git-diff, @memories, @skills & @graph reference chips.",
                    ),
                    surface_chrome("components.chat_page.component_chrome.prompt_attach_menu"),
                ],
            },
            StudioSubComponent {
                id: "composer_attachments",
                group: "Composer & Controls",
                label: "Composer Attachments",
                description: "Staged & sent image thumbnails (Ctrl+V paste / drag-drop), documents, and workspace folder picks built on Assistant-UI elements/composer-attachments with independent border, corner radius & background.",
                preview: "composer_attachments",
                controls: &[
                    cards_ctrl(
                        "components.chat_page.composer_attachments_variant",
                        "Attachment Tile Style",
                        "Assistant-UI visual thumbnail & file tiles, ChatCN compact FileCards, UIStacks attachment strip, or minimal inline pills.",
                        OPT_COMPOSER_ATTACHMENTS_VARIANT,
                    ),
                    toggle_ctrl(
                        "components.chat_page.composer_attachments_show_size",
                        "Show File Size & Path Metadata",
                        "Display file byte size and workspace path subtitles on staged and sent attachment cards.",
                    ),
                    surface_chrome("components.chat_page.component_chrome.composer_attachments"),
                ],
            },
            StudioSubComponent {
                id: "prompt_model_picker",
                group: "Composer & Controls",
                label: "Model Picker Trigger",
                description: "Model selector trigger button inside the composer toolbar — style, provider/icon visibility, effort badge mode, and independent border, radius & background.",
                preview: "prompt_model_picker",
                controls: &[
                    toggle_ctrl(
                        "components.chat_page.chatcn_show_model_picker",
                        "Show Model Picker",
                        "Display the active provider & model picker inside the prompt bar.",
                    ),
                    cards_ctrl(
                        "components.composer.model_trigger_chrome",
                        "Model Button Style",
                        "Trigger chrome inside the composer toolbar: bordered fill, border only, soft fill, accent tint, glass pill, mono tag, status dot, circular icon, or bare.",
                        OPT_MODEL_TRIGGER_CHROME,
                    ),
                    cards_ctrl(
                        "components.composer.model_trigger_display",
                        "Trigger Display Mode",
                        "Always show Full Button, collapse to Icon and smoothly expand on hover (Icon → Expand on Hover), or stay Minimal Icon Only.",
                        OPT_TRIGGER_DISPLAY_MODE,
                    ),
                    cards_ctrl(
                        "components.composer.model_picker_effort_display",
                        "Reasoning Effort Badge",
                        "Hidden by default, Icon Only (compact signal glyph), or Icon & Label (e.g. Fast / High).",
                        OPT_MODEL_EFFORT_DISPLAY,
                    ),
                    toggle_ctrl(
                        "components.composer.model_picker_show_provider",
                        "Show Provider Name",
                        "Display the active provider prefix (e.g. MiniMax /) before the model name on the trigger button.",
                    ),
                    toggle_ctrl(
                        "components.composer.model_picker_show_icon",
                        "Show Model Icon",
                        "Display the processor icon on the model picker trigger button.",
                    ),
                    surface_chrome("components.chat_page.component_chrome.prompt_model_picker"),
                ],
            },
            StudioSubComponent {
                id: "prompt_model_menu",
                group: "Composer & Controls",
                label: "Model Picker Menu",
                description: "Independent dropdown menu layout, row density, border, corner radius & background when selecting models.",
                preview: "prompt_model_menu",
                controls: &[
                    cards_ctrl(
                        "components.composer.model_picker_style",
                        "Model Menu Layout",
                        "ChatCN grouped picker, Provider Drilldown, Split Pane, Compact Tabs, or RareUI Morph Picker.",
                        OPT_MODEL_PICKER,
                    ),
                    cards_ctrl(
                        "components.chat_page.composer_menu_density",
                        "Menu Row Density",
                        "Compact dense rows or comfortable padded menu options.",
                        OPT_COMPOSER_MENU_DENSITY,
                    ),
                    surface_chrome("components.chat_page.component_chrome.prompt_model_menu"),
                ],
            },
            StudioSubComponent {
                id: "prompt_permission_mode",
                group: "Composer & Controls",
                label: "Permission Mode Trigger",
                description: "Autonomous / Balanced / Strict / Plan trigger button inside the composer toolbar — styled independently from its dropdown menu.",
                preview: "prompt_permission_mode",
                controls: &[
                    toggle_ctrl(
                        "components.chat_page.chatcn_show_permission_mode",
                        "Show Permission Mode",
                        "Show Autonomous / Balanced / Strict / Plan selector in the composer toolbar.",
                    ),
                    cards_ctrl(
                        "components.chat_page.prompt_permission_variant",
                        "Permission Trigger Style",
                        "ChatCN ghost trigger, hairline pill, mono outline chip, accent status badge, frosted glass, soft pill, status dot, or minimal circular icon.",
                        OPT_PROMPT_PERMISSION_VARIANT,
                    ),
                    cards_ctrl(
                        "components.composer.permission_trigger_display",
                        "Trigger Display Mode",
                        "Always show Full Button, collapse to Icon and smoothly expand on hover (Icon → Expand on Hover), or stay Minimal Icon Only.",
                        OPT_TRIGGER_DISPLAY_MODE,
                    ),
                    surface_chrome("components.chat_page.component_chrome.prompt_permission"),
                ],
            },
            StudioSubComponent {
                id: "prompt_permission_menu",
                group: "Composer & Controls",
                label: "Permission Mode Menu",
                description: "Independent border, corner radius, background & density for the Permission Mode dropdown menu.",
                preview: "prompt_permission_menu",
                controls: &[
                    cards_ctrl(
                        "components.chat_page.composer_menu_density",
                        "Menu Row Density",
                        "Compact dense rows or comfortable padded menu options.",
                        OPT_COMPOSER_MENU_DENSITY,
                    ),
                    surface_chrome("components.chat_page.component_chrome.prompt_permission_menu"),
                ],
            },
            StudioSubComponent {
                id: "prompt_zmode",
                group: "Composer & Controls",
                label: "ZMode Trigger",
                description: "Lite / Balanced / High / Ultra ZMode efficiency button inside the composer toolbar — styled independently from its popover menu.",
                preview: "prompt_zmode",
                controls: &[
                    toggle_ctrl(
                        "components.chat_page.chatcn_show_zmode",
                        "Show ZMode Selector",
                        "Show Lite / Balanced / High / Ultra ZMode switcher in the composer toolbar.",
                    ),
                    cards_ctrl(
                        "components.composer.concise_button_style",
                        "ZMode Button Style",
                        "Minimal Ghost, Split Cycle + Menu, Accent Solid, Soft Accent Tint, Mono Terminal, Frosted Glass, Icon Capsule, Status Dot, or Inline Mode Bar.",
                        OPT_CONCISE_BUTTON_STYLE,
                    ),
                    cards_ctrl(
                        "components.composer.zmode_trigger_display",
                        "Trigger Display Mode",
                        "Always show Full Button, collapse to Icon and smoothly expand on hover (Icon → Expand on Hover), or stay Minimal Icon Only.",
                        OPT_TRIGGER_DISPLAY_MODE,
                    ),
                    surface_chrome("components.chat_page.component_chrome.prompt_zmode"),
                ],
            },
            StudioSubComponent {
                id: "prompt_zmode_menu",
                group: "Composer & Controls",
                label: "ZMode Menu",
                description: "Independent border, corner radius, background & row density for the ZMode efficiency popover menu.",
                preview: "prompt_zmode_menu",
                controls: &[
                    cards_ctrl(
                        "components.chat_page.composer_menu_density",
                        "Menu Row Density",
                        "Compact dense rows or comfortable padded menu options.",
                        OPT_COMPOSER_MENU_DENSITY,
                    ),
                    surface_chrome("components.chat_page.component_chrome.prompt_zmode_menu"),
                ],
            },
            StudioSubComponent {
                id: "prompt_fabrickit_more_trigger",
                group: "Composer & Controls",
                label: "FabricKit 3-Dots Trigger",
                description: "Customize the bottom-right FabricKit More trigger button independently — choose dot grips, themed icons, ASCII glyphs, or Kaomoji with its own border, corner radius & background.",
                preview: "prompt_fabrickit_more_trigger",
                controls: &[
                    cards_ctrl(
                        "components.chat_page.fabrickit_more_trigger_style",
                        "Trigger Style",
                        "Corner dots, pills, themed icons, ASCII glyphs ([::], [≡], ^··), or Kaomoji ((･ω･), (•‿•), ฅ^•ﻌ•^ฅ).",
                        OPT_FABRIKIT_MORE_TRIGGER_STYLE,
                    ),
                    surface_chrome("components.chat_page.component_chrome.prompt_fabrickit_more_trigger"),
                ],
            },
            StudioSubComponent {
                id: "prompt_fabrickit_more_menu",
                group: "Composer & Controls",
                label: "FabricKit More Menu",
                description: "Customize the FabricKit More popover layout (Permission Mode & ZMode switcher) independently with its own border, corner radius & background.",
                preview: "prompt_fabrickit_more_menu",
                controls: &[
                    cards_ctrl(
                        "components.chat_page.fabrickit_more_menu_style",
                        "More Menu Layout",
                        "Clean Minimal Stack, Compact Action Cards, or Inline Segmented Drawer for one-click Permission Mode & ZMode switching.",
                        OPT_FABRIKIT_MORE_MENU_STYLE,
                    ),
                    surface_chrome("components.chat_page.component_chrome.prompt_fabrickit_more_menu"),
                ],
            },
            StudioSubComponent {
                id: "prompt_menu_panel",
                group: "Composer & Controls",
                label: "Composer Menus & Animations",
                description: "Dropdown motion (Transitions.dev Dropdown, Spring Pop, Cross-Blur Rise, Gooey Morph), menu row density, and panel border, corner radius & background for Model Picker, @Context, Permission, and ZMode menus.",
                preview: "prompt_menu_panel",
                controls: &[
                    cards_ctrl(
                        "surface.menu_open_animation",
                        "Global Menu Open Animation",
                        "Shared opening choreography applied globally across Model Picker, @Context, Permission, ZMode, Context Meter, and all workspace popovers.",
                        OPT_COMPOSER_MENU_ANIMATION,
                    ),
                    cards_ctrl(
                        "components.chat_page.composer_menu_density",
                        "Menu Item Density",
                        "Compact dense rows or comfortable padded menu options.",
                        OPT_COMPOSER_MENU_DENSITY,
                    ),
                    cards_ctrl(
                        "components.chat_page.chat_popover_style",
                        "Chat Popover Surface",
                        "Independent Gooey liquid, BeUI Popover, BeUI Morph, or Crisp popover surface exclusively for Chat Page menus.",
                        OPT_POPOVER_STYLE,
                    ),
                    surface_chrome("components.chat_page.component_chrome.prompt_menu_panel"),
                ],
            },
            StudioSubComponent {
                id: "chatcn_send_button",
                group: "Composer & Controls",
                label: "Send Button",
                description: "Morphing Send / Submitting / Stop button — choose submit icon, optional Libraries.dev MetalFx liquid-metal rim, and independent border, corner radius & background.",
                preview: "chatcn_send_button",
                controls: &[
                    cards_ctrl(
                        "components.chat_page.chatcn_send_button_icon",
                        "Send Icon",
                        "Choose the submit glyph rendered inside the Send button (customize shape via Corner Radius below).",
                        OPT_CHATCN_SEND_ICON,
                    ),
                    cards_ctrl(
                        "components.chat_page.send_button_effect",
                        "Surface Effect",
                        "Default clean surface or Libraries.dev MetalFx wandering halo.",
                        OPT_SEND_BUTTON_EFFECT,
                    ),
                    surface_chrome("components.chat_page.component_chrome.send_button"),
                ],
            },
            StudioSubComponent {
                id: "prompt_voice_mic",
                group: "Composer & Controls",
                label: "Voice Recorder",
                description: "Customize the inline composer voice input: pill style, live recording animation, and idle/recording icons across Built-in Rust Whisper, Deepgram, Groq, Sarvam, OpenAI, and Browser.",
                preview: "prompt_voice_mic",
                controls: &[
                    toggle_ctrl(
                        "components.chat_page.chatcn_show_voice_mic",
                        "Show Voice Control",
                        "Display the speech-to-text microphone trigger in the prompt composer.",
                    ),
                    cards_ctrl(
                        "components.chat_page.prompt_voice_mic_variant",
                        "Voice Recorder Style",
                        "Choose between compact toolbar pills, Morph Voice Input, Breeze Murmur, BeUI Voice Note, Full-Composer Voice Deck, Assistant-UI Composer Voice, or Tweenly AI Recorder.",
                        OPT_PROMPT_VOICE_MIC_VARIANT,
                    ),
                    cards_ctrl(
                        "components.chat_page.prompt_voice_mic_animation",
                        "Recording Animation",
                        "Live visual animation rendered inside the voice pill while capturing audio.",
                        OPT_PROMPT_VOICE_MIC_ANIMATION,
                    ),
                    cards_ctrl(
                        "components.chat_page.prompt_voice_mic_idle_icon",
                        "Idle Trigger Icon",
                        "Icon shown inside the composer voice button when ready to record.",
                        OPT_PROMPT_VOICE_MIC_IDLE_ICON,
                    ),
                    cards_ctrl(
                        "components.chat_page.prompt_voice_mic_active_icon",
                        "Recording / Stop Icon",
                        "Icon shown inside the voice button while actively recording.",
                        OPT_PROMPT_VOICE_MIC_ACTIVE_ICON,
                    ),
                    surface_chrome("components.chat_page.component_chrome.prompt_voice_mic"),
                ],
            },
            StudioSubComponent {
                id: "chatcn_reasoning_effort",
                group: "Composer & Controls",
                label: "Reasoning Effort",
                description: "Thinking depth selector (Auto / Low / Medium / High / Max) inside the model & composer controls.",
                preview: "chatcn_reasoning_effort",
                controls: &[cards_ctrl(
                    "components.composer.thinking_selector_style",
                    "Effort Selector Style",
                    "ChatCN segmented Reasoning Effort control or signal grid pills.",
                    OPT_THINKING_SELECTOR_STYLE,
                ),
                    surface_chrome("components.chat_page.component_chrome.chatcn_reasoning_effort"),
                ],
            },
            StudioSubComponent {
                id: "chatcn_context_meter",
                group: "Composer & Controls",
                label: "Context Meter Trigger",
                description: "Pure trigger gauge button in the composer toolbar (Pie Ring, Progress Bar, Assistant-UI, SmoothUI, KokonutUI, UIStacks, AI Elements, BeUI, BeUI Pro, UIArc, or React Bits ContextMeter) — never overrides your Context Meter Menu.",
                preview: "chatcn_context_meter",
                controls: &[
                    toggle_ctrl(
                        "components.chat_page.chatcn_show_context_meter",
                        "Show Context Meter",
                        "Display the live context token gauge in the prompt composer.",
                    ),
                    cards_ctrl(
                        "components.chat_page.chatcn_context_meter_variant",
                        "Meter Trigger Variant",
                        "Changes ONLY the toolbar gauge trigger — breakdown menu is controlled independently in Context Meter Menu.",
                        OPT_CHATCN_CONTEXT_METER,
                    ),
                    surface_chrome("components.chat_page.component_chrome.context_meter"),
                ],
            },
            StudioSubComponent {
                id: "chatcn_context_meter_menu",
                group: "Composer & Controls",
                label: "Context Meter Menu",
                description: "Independent portaled breakdown popover opened by any Context Meter Trigger — choose ChatCN, KokonutUI Bayer Dither, Assistant-UI, AI Elements, BeUI Segmented, or React Bits ContextMeter with custom border, radius & background.",
                preview: "chatcn_context_meter_menu",
                controls: &[
                    cards_ctrl(
                        "components.chat_page.context_meter_menu_style",
                        "Breakdown Menu Style",
                        "Detailed Breakdown, Compact Tier Bars, Minimal Readout, KokonutUI Bayer Dither, Assistant-UI, AI Elements, BeUI Segmented, or React Bits ContextMeter.",
                        OPT_CONTEXT_METER_MENU_STYLE,
                    ),
                    cards_ctrl(
                        "surface.menu_open_animation",
                        "Global Menu Open Animation",
                        "Shared opening choreography applied uniformly across Context Meter, Model Picker, ZMode, Permission, Attachments, and all workspace popovers.",
                        OPT_COMPOSER_MENU_ANIMATION,
                    ),
                    surface_chrome("components.chat_page.component_chrome.context_meter_menu"),
                ],
            },
            StudioSubComponent {
                id: "chatcn_inline_chip",
                group: "Composer & Controls",
                label: "Inline Chip",
                description: "Inline context mention chips (@workspace, @memories, @skills, @graph) in ChatCN or BoardUI Chip style with border, radius & background controls.",
                preview: "chatcn_inline_chip",
                controls: &[
                    toggle_ctrl(
                        "components.chat_page.chatcn_show_inline_chips",
                        "Show Inline Context Chips",
                        "Render active @context mentions as compact removable inline chips.",
                    ),
                    cards_ctrl(
                        "components.chat_page.inline_chip_style",
                        "Chip Style",
                        "ChatCN inline context chip or BoardUI tactile precision chip.",
                        OPT_INLINE_CHIP_STYLE,
                    ),
                    surface_chrome("components.chat_page.component_chrome.inline_chip"),
                ],
            },
            StudioSubComponent {
                id: "uistacks_connectors_strip",
                group: "Composer & Controls",
                label: "Connectors Strip",
                description: "UIStacks live MCP, Web Search, Browser, Telegram & LSP connector status strip above the composer.",
                preview: "uistacks_connectors_strip",
                controls: &[
                    toggle_ctrl(
                        "components.chat_page.chatcn_show_connectors_strip",
                        "Show Connectors Strip",
                        "Display active workspace integrations above the prompt composer.",
                    ),
                    cards_ctrl(
                        "components.chat_page.uistacks_connectors_variant",
                        "Connectors Strip Style",
                        "Full connector pills, compact status dots, or minimal connected count pill.",
                        OPT_UISTACKS_CONNECTORS_VARIANT,
                    ),
                    surface_chrome("components.chat_page.component_chrome.uistacks_connectors_strip"),
                ],
            },
            // ── Group 4: Live Activity & Reasoning ───────────────────────────
            StudioSubComponent {
                id: "chatcn_thinking_indicator",
                group: "Live Activity & Reasoning",
                label: "Thinking Animation",
                description: "Pure Thinking text animation styles (Shimmer Sweep, BeUI Shimmer, AI Elements Shimmer, Transitions.dev Blur-Swap, Live Timer, Soft Pulse, Letter Wave, Optical Blur, Accent Liquid Flow) paired cleanly with your Thinking Loader.",
                preview: "chatcn_thinking_indicator",
                controls: &[
                    cards_ctrl(
                        "components.chat_page.chatcn_thinking_variant",
                        "Thinking Animation Style",
                        "Choose how the `Thinking…` indicator animates — Shimmer Sweep, RareUI Animated Icon + Shimmer, Icon-Only Animated Phase, BeUI, AI Elements, Transitions.dev Blur-Swap, or Kinetic text styles.",
                        OPT_CHATCN_THINKING_VARIANT,
                    ),
                    toggle_ctrl(
                        "components.chat_page.chatcn_thinking_show_loader",
                        "Show Companion Loader",
                        "Pair the thinking animation with your chosen loader from Thinking Loader & Progress Bar (turn off for icon-only or text-only).",
                    ),
                    surface_chrome("components.chat_page.component_chrome.thinking_indicator"),
                ],
            },
            StudioSubComponent {
                id: "chatcn_thinking_loader",
                group: "Live Activity & Reasoning",
                label: "Thinking Loader & Progress Bar",
                description: "Dedicated loading animation paired with thinking and live status — Transitions.dev 4×4 Matrix Dots, RareUI Animated Phase Icon, Contextual Phase Icon, BeUI Agent Progress, EaseUI Pixel Grid, Assistant-UI loaders, or None.",
                preview: "chatcn_thinking_loader",
                controls: &[
                    toggle_ctrl(
                        "components.chat_page.chatcn_thinking_show_loader",
                        "Enable Loader Animation",
                        "Add or remove the animated loader glyph alongside thinking rows.",
                    ),
                    cards_ctrl(
                        "components.chat_page.chatcn_thinking_loader_style",
                        "Loader Style",
                        "Pick Transitions.dev Matrix Dots, RareUI Animated Phase Icons, Contextual Phase Icon, BeUI Agent Progress, EaseUI Pixel Grid, Assistant-UI loaders, or None.",
                        OPT_CHATCN_THINKING_LOADER_STYLE,
                    ),
                    cards_ctrl(
                        "components.chat_page.thinking_orb_state",
                        "Thinking Orb Mode",
                        "Use Auto to follow live agent phases automatically, or pin a specific Libraries Thinking Orb animation.",
                        OPT_THINKING_ORB_STATE,
                    ),
                    toggle_ctrl(
                        "components.chat_page.chatcn_matrix_rounded",
                        "Circular Matrix Dots",
                        "Use rounded circular dots (ON) or crisp pixel squares (OFF) for the Transitions.dev Matrix Dot Loader.",
                    ),
                    cards_ctrl(
                        "components.chat_page.chatcn_thinking_loader_speed",
                        "Animation Cadence",
                        "Control the cycle speed of the animated loader.",
                        OPT_LOADER_SPEED,
                    ),
                    cards_ctrl(
                        "components.chat_page.chatcn_thinking_loader_dot_tone",
                        "Loader Dot & Active Colors",
                        "Choose a preset palette or pick custom active and resting hex colors for the animated loader dots.",
                        OPT_THINKING_LOADER_DOT_TONE,
                    ),
                    surface_chrome("components.chat_page.component_chrome.thinking_loader"),
                ],
            },
            StudioSubComponent {
                id: "chatcn_run_status",
                group: "Live Activity & Reasoning",
                label: "Live State Animation",
                description: "Customize live phase transitions (`Thinking`, `Planning`, `Searching`, `Reading`, `Editing`, `Running`, `Writing`) independently from loaders — with Transitions.dev Blur/Slide/Focus Swaps, Kinetic Word Flip, BeUI Reasoning Text, RareUI AI Status, and customizable unique phase words.",
                preview: "chatcn_run_status",
                controls: &[
                    cards_ctrl(
                        "components.chat_page.chatcn_run_status_variant",
                        "Live State Style",
                        "How live agent status phrases animate cleanly between Thinking, Planning, Searching, Reading, Editing, Running & Writing (loader separated).",
                        OPT_CHATCN_RUN_STATUS_VARIANT,
                    ),
                    cards_ctrl(
                        "components.chat_page.agent_phase_vocabulary",
                        "Action & Phase Words",
                        "Customize the words shown while the agent thinks, plans, searches, reads, edits, runs commands, and writes (or define your own Custom Words).",
                        OPT_AGENT_PHASE_VOCABULARY,
                    ),
                    toggle_ctrl(
                        "components.chat_page.chatcn_run_status_show_loader",
                        "Show Companion Loader",
                        "Optionally pair your separate Thinking Loader alongside live phase transitions (OFF by default so Live State animates alone).",
                    ),
                    toggle_ctrl(
                        "components.chat_page.chatcn_run_status_show_icon",
                        "Show Phase Icon",
                        "Display contextual icons (sparkle, compass, search, file, pencil, terminal) for each live phase.",
                    ),
                    toggle_ctrl(
                        "components.chat_page.chatcn_run_status_show_timer",
                        "Show Elapsed Timer",
                        "Show live tabular elapsed seconds alongside the active state.",
                    ),
                    surface_chrome("components.chat_page.component_chrome.run_status"),
                ],
            },
            StudioSubComponent {
                id: "chatcn_streaming_caret",
                group: "Live Activity & Reasoning",
                label: "Streaming Caret",
                description: "Live animated cursor trailing the final word of assistant Markdown prose while tokens arrive in real time.",
                preview: "chatcn_streaming_caret",
                controls: &[
                    toggle_ctrl(
                        "components.chat_page.chatcn_streaming_caret",
                        "Show Streaming Caret",
                        "Display a live animated cursor at the end of streaming assistant text.",
                    ),
                    cards_ctrl(
                        "components.chat_page.chatcn_streaming_caret_style",
                        "Streaming Caret Style",
                        "Pulse Dot (ChatGPT), Vertical Beam (Claude), Terminal Block, Rounded Accent Pill, Halo Spark, Underscore, or Liquid Gradient.",
                        OPT_STREAMING_CARET_STYLE,
                    ),
                    surface_chrome("components.chat_page.component_chrome.chatcn_streaming_caret"),
                ],
            },
            StudioSubComponent {
                id: "chatcn_reasoning_stream",
                group: "Live Activity & Reasoning",
                label: "Reasoning Stream",
                description: "Live 5-line auto-scrolling reasoning stream viewport (Transitions.dev Reasoning Stream default) — independently customizable from collapsible Thinking Style.",
                preview: "chatcn_reasoning_stream",
                controls: &[
                    cards_ctrl(
                        "components.chat_page.chatcn_reasoning_stream_style",
                        "Reasoning Stream Style",
                        "Transitions.dev Reasoning Stream (Default), BeUI Agent Activity Stream, AICSS Scrollable Reasoning, Accent Rail Scroll, or Terminal Monologue Stream.",
                        OPT_CHATCN_REASONING_STREAM_STYLE,
                    ),
                    surface_chrome("components.chat_page.component_chrome.reasoning_stream"),
                ],
            },
            StudioSubComponent {
                id: "chatcn_reasoning",
                group: "Live Activity & Reasoning",
                label: "Thinking Style",
                description: "Collapsible thought disclosure style and live thinking visibility (Show While Thinking → Auto-Hide, Always Hide, or Always Show).",
                preview: "chatcn_reasoning",
                controls: &[
                    cards_ctrl(
                        "components.chat_page.chatcn_reasoning_live_visibility",
                        "Thoughts While Thinking",
                        "Control whether Thought process auto-opens while thinking and folds when done, stays Always Hidden, or stays Always Shown.",
                        OPT_REASONING_LIVE_VISIBILITY,
                    ),
                    cards_ctrl(
                        "components.chat_page.chatcn_reasoning_variant",
                        "Thinking Disclosure Style",
                        "Minimal chevron line, inline vertical guide, structured card, KokonutUI AI Reasoning, or Terminal Monologue.",
                        OPT_CHATCN_REASONING_VARIANT,
                    ),
                    surface_chrome("components.chat_page.component_chrome.reasoning"),
                ],
            },

            // ── Group 5: Markdown & Rich Content ─────────────────────────────
            StudioSubComponent {
                id: "chatcn_markdown",
                group: "Markdown & Rich Content",
                label: "Markdown",
                description: "Classic Zenko Markdown theme & variants — accent headings, bold emphasis highlights, editorial prose rhythm, tinted inline code, and animated links.",
                preview: "chatcn_markdown",
                controls: &[
                    cards_ctrl(
                        "components.chat_page.markdown_style",
                        "Markdown Theme Variant",
                        "Classic Zenko theme with accent headings & emphasis, ChatCN monochrome, Compact Technical Docs, Editorial Accent Rail, or Developer Mono.",
                        OPT_MARKDOWN_STYLE,
                    ),
                    cards_ctrl(
                        "components.chat_page.heading_style",
                        "Heading Style",
                        "Theme Accent, Accent Left Bar, Accent Hairline, Soft Accent Tint, or Neutral Foreground.",
                        OPT_HEADING_STYLE,
                    ),
                    cards_ctrl(
                        "components.chat_page.emphasis_style",
                        "Bold Emphasis Style",
                        "Theme Accent, Kobra Marker, Soft Accent Pill, Marker Pen Stroke, or Neutral Bold.",
                        OPT_EMPHASIS_STYLE,
                    ),
                    cards_ctrl(
                        "components.chat_page.chatcn_inline_code_variant",
                        "Inline Code / Badge Pill",
                        "Customize inline code badges (`bgrep`, commands, symbols): Surface Pill, Accent Tint, Accent Filled, Hairline Outline, or Minimal Mono.",
                        OPT_CHATCN_INLINE_CODE_VARIANT,
                    ),
                    cards_ctrl(
                        "components.chat_page.prose_density",
                        "Prose Rhythm",
                        "Compact Technical, Comfortable default, or Editorial Relaxed line-height & spacing.",
                        OPT_PROSE_DENSITY,
                    ),
                    cards_ctrl(
                        "components.chat_page.chatcn_markdown_density",
                        "Markdown Type Scale",
                        "Default 15/24 scale or Comfortable 16/26 reading scale.",
                        OPT_CHATCN_MARKDOWN_DENSITY,
                    ),
                    cards_ctrl(
                        "components.chat_page.chat_checkbox_style",
                        "Markdown Checklist Checkboxes",
                        "BeUI spring stroke-draw checkbox, crisp square, or soft circle for `- [x]` Markdown checklists.",
                        OPT_CHECKBOX_STYLE,
                    ),
                    surface_chrome("components.chat_page.component_chrome.chatcn_markdown"),
                ],
            },
            StudioSubComponent {
                id: "chatcn_streaming_text",
                group: "Markdown & Rich Content",
                label: "Streaming Text & Response",
                description: "Cadence-smoothed ChatCN streaming reveal or BeUI Streaming Response with border, radius & background controls.",
                preview: "chatcn_streaming_text",
                controls: &[
                    cards_ctrl(
                        "components.chat_page.streaming_style",
                        "Streaming Container Style",
                        "ChatCN Streaming Text or BeUI Streaming Response shell.",
                        OPT_STREAMING_STYLE_CHATCN,
                    ),
                    toggle_ctrl(
                        "components.chat_page.chatcn_streaming_cadence",
                        "Smooth Streaming Cadence",
                        "Release bursty token chunks at a calm, steady reading pace.",
                    ),
                    surface_chrome("components.chat_page.component_chrome.streaming"),
                ],
            },
            StudioSubComponent {
                id: "chatcn_code_block",
                group: "Markdown & Rich Content",
                label: "Code Block",
                description: "Multi-line syntax-highlighted code blocks (separated from single-line Command Blocks / Snippets) with per-component border, radius & background.",
                preview: "chatcn_code_block",
                controls: &[
                    cards_ctrl(
                        "components.chat_page.code_block_style",
                        "Code Block Component",
                        "ChatCN, RareUI, shadcn, BeUI, Kobra, or EaseUI multi-line code block renderers.",
                        OPT_CODE_BLOCK_STYLE_CHATCN,
                    ),
                    toggle_ctrl(
                        "components.chat_page.chatcn_code_line_numbers",
                        "Show Line Numbers",
                        "Display sticky line numbers in fenced code blocks.",
                    ),
                    toggle_ctrl(
                        "components.chat_page.chatcn_code_wrap",
                        "Wrap Long Lines",
                        "Wrap long lines inside code blocks instead of horizontal scrolling.",
                    ),
                    surface_chrome("components.chat_page.component_chrome.code_block"),
                ],
            },
            StudioSubComponent {
                id: "chatcn_inline_code",
                group: "Markdown & Rich Content",
                label: "Inline Code",
                description: "Monospace inline code tokens inside prose with click-to-copy feedback.",
                preview: "chatcn_inline_code",
                controls: &[
                    cards_ctrl(
                        "components.chat_page.chatcn_inline_code_variant",
                        "Inline Code Style",
                        "Bordered surface pill, subtle accent-tinted token, or clean plain monospace.",
                        OPT_CHATCN_INLINE_CODE_VARIANT,
                    ),
                    surface_chrome("components.chat_page.component_chrome.chatcn_inline_code"),
                ],
            },
            StudioSubComponent {
                id: "chatcn_table",
                group: "Markdown & Rich Content",
                label: "Table",
                description: "Responsive GFM data tables with horizontal scroll, sticky header, and CSV/Markdown copy.",
                preview: "chatcn_table",
                controls: &[
                    cards_ctrl(
                        "components.chat_page.chatcn_table_variant",
                        "Table Layout",
                        "Clean horizontal rules, zebra-striped rows, or structured bordered grid.",
                        OPT_CHATCN_TABLE_VARIANT,
                    ),
                    surface_chrome("components.chat_page.component_chrome.chatcn_table"),
                ],
            },
            StudioSubComponent {
                id: "chatcn_prompt_card",
                group: "Markdown & Rich Content",
                label: "Prompt / Canvas Card",
                description: "Theme-native prompt & reusable draft card for ```prompt / ```canvas blocks and ready-to-paste prompt callouts, with one-click Copy and Fullscreen Expand viewer.",
                preview: "chatcn_prompt_card",
                controls: &[
                    toggle_ctrl(
                        "components.chat_page.chatcn_enable_prompt_cards",
                        "Render Prompt Canvas Cards",
                        "Display fenced prompt/canvas blocks and prompt-handoff callouts as structured copyable cards instead of plain blockquotes or code blocks.",
                    ),
                    cards_ctrl(
                        "components.chat_page.chatcn_prompt_card_variant",
                        "Prompt Card Style",
                        "Canvas Card, Framed Header Bar, Editorial Accent Rail, Minimal Hairline, Soft Accent Canvas, or Mono Spec Sheet.",
                        OPT_CHATCN_PROMPT_CARD_VARIANT,
                    ),
                    surface_chrome("components.chat_page.component_chrome.chatcn_prompt_card"),
                ],
            },
            StudioSubComponent {
                id: "chatcn_zcraft_card",
                group: "Markdown & Rich Content",
                label: "Document Output Card",
                description: "Minimal ChatGPT-style ZCraft file card (PDF, PPTX, DOCX, XLSX): click icon to open in desktop app, click card for right-side live preview, click right icon to download.",
                preview: "chatcn_zcraft_card",
                controls: &[
                    cards_ctrl(
                        "components.chat_page.chatcn_zcraft_card_variant",
                        "Card Style",
                        "Minimal File Card, Soft Pill, Hairline Row, or Editorial Accent Rail.",
                        OPT_CHATCN_ZCRAFT_CARD_VARIANT,
                    ),
                    cards_ctrl(
                        "components.chat_page.chatcn_zcraft_icon_style",
                        "Document Icons",
                        "Choose semantic colored format icons or clean non-colored monochrome / theme-accent icons.",
                        OPT_CHATCN_ZCRAFT_ICON_STYLE,
                    ),
                    surface_chrome("components.chat_page.component_chrome.chatcn_zcraft_card"),
                ],
            },
            StudioSubComponent {
                id: "chatcn_image_generation",
                group: "Markdown & Rich Content",
                label: "Image & SVG Generation",
                description: "Zero-layout-shift progressive reveal animations (@beui/image-generation + custom studio variants) for ZStudio, Python/shell SVG/PNG renders, and image models — with independent frame border, corner radius, and background.",
                preview: "chatcn_image_generation",
                controls: &[
                    toggle_ctrl(
                        "components.chat_page.chatcn_image_gen_enabled",
                        "Animate Image & SVG Rendering",
                        "Show progressive generation surfaces while images, SVGs, or diagrams render.",
                    ),
                    cards_ctrl(
                        "components.chat_page.chatcn_image_gen_variant",
                        "Image & SVG Animation Style",
                        "beUI Dither Field, Diffusion Latent Veil, Vector Scanline Sweep, Quantized Tile Matrix, or Studio Silk Shimmer.",
                        OPT_CHATCN_IMAGE_GEN_VARIANT,
                    ),
                    cards_ctrl(
                        "components.chat_page.chatcn_image_gen_size",
                        "Image Canvas Size",
                        "Compact (270px), Balanced (420px), or Full Width container.",
                        OPT_CHATCN_MEDIA_GEN_SIZE,
                    ),
                    cards_ctrl(
                        "components.chat_page.chatcn_image_gen_badge_visibility",
                        "Resolution Badge Visibility",
                        "Show dimensions pill only on hover (Default), pin always visible, or hide completely.",
                        OPT_CHATCN_MEDIA_BADGE_VISIBILITY,
                    ),
                    toggle_ctrl(
                        "components.chat_page.chatcn_image_gen_interactive",
                        "Interactive Pointer Field",
                        "Let active dither dots & diffusion glows gently follow cursor movement.",
                    ),
                    toggle_ctrl(
                        "components.chat_page.chatcn_image_gen_show_prompt",
                        "Show Prompt Caption",
                        "Display the quoted image/SVG prompt caption beneath the media frame.",
                    ),
                    surface_chrome("components.chat_page.component_chrome.chatcn_image_generation"),
                ],
            },
            StudioSubComponent {
                id: "chatcn_video_generation",
                group: "Markdown & Rich Content",
                label: "Video & Motion Generation",
                description: "Cinema progressive rendering animations & custom Zenko-themed video player controls (zero browser blue scrubbers) for ZStudio, FFmpeg, and motion renders — with independent border, corner radius, and background.",
                preview: "chatcn_video_generation",
                controls: &[
                    toggle_ctrl(
                        "components.chat_page.chatcn_video_gen_enabled",
                        "Animate Video & Motion Rendering",
                        "Show progressive cinema rendering surfaces while videos, GIFs, or animations compile.",
                    ),
                    cards_ctrl(
                        "components.chat_page.chatcn_video_gen_variant",
                        "Video & Motion Animation Style",
                        "Cinema Dither Reel, Keyframes Filmstrip, Studio Timeline & DSP, Cinema Aperture Iris, or Broadcast Scanline Reel.",
                        OPT_CHATCN_VIDEO_GEN_VARIANT,
                    ),
                    cards_ctrl(
                        "components.chat_page.chatcn_video_player_style",
                        "Video Player Controls Style",
                        "Floating Theme Pill, Minimal Bottom Scrim, or Cinema Studio Dock inheriting your active 60/30/10 theme.",
                        OPT_CHATCN_VIDEO_PLAYER_STYLE,
                    ),
                    cards_ctrl(
                        "components.chat_page.chatcn_video_gen_size",
                        "Video Canvas Size",
                        "Compact (270px), Balanced (420px), or Full Width container.",
                        OPT_CHATCN_MEDIA_GEN_SIZE,
                    ),
                    cards_ctrl(
                        "components.chat_page.chatcn_video_gen_badge_visibility",
                        "Resolution & FPS Badge Visibility",
                        "Show dimensions & FPS pill only on hover (Default), pin always visible, or hide completely.",
                        OPT_CHATCN_MEDIA_BADGE_VISIBILITY,
                    ),
                    toggle_ctrl(
                        "components.chat_page.chatcn_video_gen_interactive",
                        "Interactive Pointer Field",
                        "Let active cinema dither fields gently follow cursor movement while rendering.",
                    ),
                    toggle_ctrl(
                        "components.chat_page.chatcn_video_gen_show_prompt",
                        "Show Prompt Caption",
                        "Display the quoted video prompt caption beneath the player frame.",
                    ),
                    surface_chrome("components.chat_page.component_chrome.chatcn_video_generation"),
                ],
            },
            StudioSubComponent {
                id: "chatcn_math",
                group: "Markdown & Rich Content",
                label: "Math (KaTeX)",
                description: "Lazy-loaded KaTeX LaTeX formula renderer for fenced `math` / `latex` blocks with copyable source.",
                preview: "chatcn_math",
                controls: &[
                    toggle_ctrl(
                        "components.chat_page.chatcn_enable_math",
                        "Render Math Blocks (KaTeX)",
                        "Render fenced math/latex blocks with KaTeX instead of raw code.",
                    ),
                    cards_ctrl(
                        "components.chat_page.chatcn_math_variant",
                        "Math Block Presentation",
                        "Clean block, framed formula card, accent left rail, or centered editorial showcase.",
                        OPT_CHATCN_MATH_VARIANT,
                    ),
                    surface_chrome("components.chat_page.component_chrome.chatcn_math"),
                ],
            },
            StudioSubComponent {
                id: "chatcn_mermaid",
                group: "Markdown & Rich Content",
                label: "Mermaid Diagrams",
                description: "Theme-bound Mermaid diagram renderer with interactive zoom dialog and source/diagram toggle.",
                preview: "chatcn_mermaid",
                controls: &[
                    toggle_ctrl(
                        "components.chat_page.chatcn_enable_mermaid",
                        "Render Mermaid Diagrams",
                        "Render fenced mermaid blocks as live theme-matched interactive SVG diagrams.",
                    ),
                    cards_ctrl(
                        "components.chat_page.chatcn_mermaid_variant",
                        "Diagram Container Style",
                        "Card + toolbar, frameless canvas, blueprint dot grid, or compact engineering frame.",
                        OPT_CHATCN_MERMAID_VARIANT,
                    ),
                    surface_chrome("components.chat_page.component_chrome.chatcn_mermaid"),
                ],
            },
            StudioSubComponent {
                id: "chatcn_file_card",
                group: "Markdown & Rich Content",
                label: "File Card",
                description: "Attachment and generated artifact cards displaying type icon, filename, size, and actions.",
                preview: "chatcn_file_card",
                controls: &[cards_ctrl(
                    "components.chat_page.chatcn_file_card_variant",
                    "File Card Variant",
                    "Full metadata card or compact single-line pill.",
                    OPT_CHATCN_FILE_CARD_VARIANT,
                ),
                    surface_chrome("components.chat_page.component_chrome.chatcn_file_card"),
                ],
            },
            StudioSubComponent {
                id: "chatcn_json_viewer",
                group: "Markdown & Rich Content",
                label: "JSON Viewer",
                description: "Collapsible, searchable structured JSON tree viewer for structured tool & API outputs.",
                preview: "chatcn_json_viewer",
                controls: &[
                    toggle_ctrl(
                        "components.chat_page.chatcn_enable_json_viewer",
                        "Interactive JSON Viewer",
                        "Render fenced JSON blocks with the collapsible searchable JSON tree viewer.",
                    ),
                    cards_ctrl(
                        "components.chat_page.chatcn_json_viewer_variant",
                        "JSON Tree Style",
                        "Structured tree card, compact dense mono, accent guide rail, or borderless inline tree.",
                        OPT_CHATCN_JSON_VIEWER_VARIANT,
                    ),
                    surface_chrome("components.chat_page.component_chrome.chatcn_json_viewer"),
                ],
            },
            StudioSubComponent {
                id: "chatcn_ansi_output",
                group: "Markdown & Rich Content",
                label: "ANSI Output",
                description: "Terminal output block parsing ANSI escape sequences with exit code, duration, and wrap toggle.",
                preview: "chatcn_ansi_output",
                controls: &[
                    toggle_ctrl(
                        "components.chat_page.chatcn_enable_ansi",
                        "Render ANSI Terminal Blocks",
                        "Render fenced ansi/terminal blocks and bash outputs with ANSI color parsing.",
                    ),
                    cards_ctrl(
                        "components.chat_page.chatcn_ansi_output_variant",
                        "Terminal Block Style",
                        "Terminal card, minimal console, accent top edge, or recessed log frame.",
                        OPT_CHATCN_ANSI_OUTPUT_VARIANT,
                    ),
                    surface_chrome("components.chat_page.component_chrome.chatcn_ansi_output"),
                ],
            },
            StudioSubComponent {
                id: "chatcn_snippet",
                group: "Markdown & Rich Content",
                label: "Command Block / Snippet",
                description: "Single-line copyable CLI command bar & endpoint snippet (separated from multi-line Code Blocks) — ChatCN Snippet, AIMRAN Copy Command, Halaska CopyInput, or AI Elements Snippet.",
                preview: "chatcn_snippet",
                controls: &[
                    cards_ctrl(
                        "components.chat_page.chatcn_snippet_variant",
                        "Command Block Component",
                        "ChatCN Snippet, AIMRAN sweeping Copy Command, Halaska CopyInput, or AI Elements Snippet.",
                        OPT_CHATCN_SNIPPET_VARIANT,
                    ),
                    surface_chrome("components.chat_page.component_chrome.chatcn_snippet"),
                ],
            },
            StudioSubComponent {
                id: "chatcn_link_hover",
                group: "Markdown & Rich Content",
                label: "Link Hover Effects",
                description: "Interactive underline & SVG hover motion exclusively for Chat Page markdown prose and citation links.",
                preview: "chatcn_link_hover",
                controls: &[
                    cards_ctrl(
                        "components.chat_page.link_hover_style",
                        "Link Hover Animation",
                        "Underline & SVG hover effect applied across Chat Page markdown links.",
                        OPT_LINK_HOVER_STYLE,
                    ),
                    surface_chrome("components.chat_page.component_chrome.chatcn_link_hover"),
                ],
            },
            StudioSubComponent {
                id: "chatcn_sources",
                group: "Markdown & Rich Content",
                label: "Sources Drawer",
                description: "Collapsible turn-level website sources drawer with real site favicons and independent border, radius & background.",
                preview: "chatcn_sources",
                controls: &[
                    cards_ctrl(
                        "components.chat_page.chatcn_sources_variant",
                        "Sources Drawer Component",
                        "ChatCN Sources, BeUI Sources, AI Elements, UIStacks Row, SmoothUI, or KokonutUI expandable source drawer.",
                        OPT_SOURCES_DRAWER_STYLE,
                    ),
                    toggle_ctrl(
                        "components.chat_page.chatcn_show_sources",
                        "Show Sources Drawer",
                        "Auto-collect and display cited website URLs with favicons on grounded replies.",
                    ),
                    surface_chrome("components.chat_page.component_chrome.sources"),
                ],
            },
            StudioSubComponent {
                id: "chatcn_citations",
                group: "Markdown & Rich Content",
                label: "Inline Citations",
                description: "Independent inline clickable citation chips & hover previews separated from the turn Sources Drawer.",
                preview: "chatcn_citations",
                controls: &[
                    cards_ctrl(
                        "components.chat_page.citations_style",
                        "Inline Citations Style",
                        "AICSS inline chips, UIStacks superscript citations, KokonutUI hover previews, BeUI citation badges, or minimal domain pills.",
                        OPT_INLINE_CITATIONS_STYLE,
                    ),
                    surface_chrome("components.chat_page.component_chrome.citations"),
                ],
            },

            // ── Group 6: Specialized Tools (Pure Tool Header + Trailing Output Status + Per-Tool Drawers) ──
            StudioSubComponent {
                id: "chatcn_tool_call",
                group: "Specialized Tools",
                label: "Tool Header",
                description: "Pure per-tool clickable header row customization for individual tool calls (Inline, Inline + Assistant-UI merged, BeUI + Assistant-UI merged, Card, Assistant-UI, AI Elements, BeUI Result, BeautifulUI Chips, EaseUI Chip, or React Bits CallChip). Trailing right-side status/latency lives in Tool Header Output & Status below; expandable bodies live in Drawer entries.",
                preview: "chatcn_tool_call",
                controls: &[
                    cards_ctrl(
                        "components.chat_page.chatcn_tool_variant",
                        "Tool Header Style",
                        "Controls the clickable tool header row across all individual tools (Inline, Inline + Assistant-UI, BeUI + Assistant-UI, Card, Assistant-UI, AI Elements, BeUI Result, BeautifulUI Chips, EaseUI Chip, or React Bits CallChip).",
                        OPT_CHATCN_TOOL_VARIANT,
                    ),
                    toggle_ctrl(
                        "components.chat_page.chatcn_specialized_tools",
                        "Use Specialized Tool Drawers",
                        "Open specialized drawer bodies for bash, diffs, files, web search, code exec, browser, and memory tools.",
                    ),
                    surface_chrome("components.chat_page.component_chrome.tool_call"),
                ],
            },
            StudioSubComponent {
                id: "chatcn_tool_status",
                group: "Specialized Tools",
                label: "Tool Header Output & Status",
                description: "Independent right-side status indicator, circular animation & execution latency rendered at the trailing end of tool header rows (Duration + Check, React Bits StatusMark circular morph, React Bits CallChip fill-wipe pill, ChatCN RunStatus, Tinted Pill, Dot + Latency, Duration Only, or Hidden).",
                preview: "chatcn_tool_status",
                controls: &[
                    cards_ctrl(
                        "components.chat_page.chatcn_tool_status_style",
                        "Trailing Status Style",
                        "Choose the right-end status glyph & timing readout rendered across Tool Header rows.",
                        OPT_CHATCN_TOOL_STATUS_STYLE,
                    ),
                    toggle_ctrl(
                        "components.chat_page.chatcn_tool_status_show_duration",
                        "Show Latency Duration",
                        "Display tabular millisecond / second execution latency alongside the status glyph.",
                    ),
                    surface_chrome("components.chat_page.component_chrome.tool_status"),
                ],
            },
            StudioSubComponent {
                id: "chatcn_tool_bash",
                group: "Specialized Tools",
                label: "Drawer: Bash / Shell",
                description: "Expanded drawer body for shell_exec / pty commands (ChatCN Terminal Drawer, Assistant-UI Terminal Block, Assistant-UI Code Runner, AIMRAN Copy Command, or KokonutUI AI Terminal). Header row is controlled by Tool Header.",
                preview: "chatcn_tool_bash",
                controls: &[
                    cards_ctrl(
                        "components.chat_page.chatcn_tool_bash_variant",
                        "Terminal Drawer Component",
                        "ChatCN Terminal Drawer, Assistant-UI Terminal Block, Assistant-UI Code Runner, AIMRAN Copy Command, or KokonutUI AI Terminal.",
                        OPT_CHATCN_TOOL_BASH_VARIANT,
                    ),
                    surface_chrome("components.chat_page.component_chrome.chatcn_tool_bash"),
                ],
            },
            StudioSubComponent {
                id: "chatcn_tool_code_exec",
                group: "Specialized Tools",
                label: "Drawer: Code Exec",
                description: "Expanded drawer body for sandboxed script execution showing language, script, stdout, stderr, and return value.",
                preview: "chatcn_tool_code_exec",
                controls: &[
                    cards_ctrl(
                        "components.chat_page.chatcn_tool_code_exec_variant",
                        "Code Exec Drawer Component",
                        "ChatCN Code Exec drawer or Assistant-UI Code Runner.",
                        OPT_CHATCN_TOOL_CODE_EXEC_VARIANT,
                    ),
                    surface_chrome("components.chat_page.component_chrome.chatcn_tool_code_exec"),
                ],
            },
            StudioSubComponent {
                id: "chatcn_tool_file_edit",
                group: "Specialized Tools",
                label: "Drawer: File Edit & Diff",
                description: "Expanded drawer body for file edits & patches (ChatCN File Edit Diff, Assistant-UI Code/Reviewable Diff, BeUI Pro Diff, KokonutUI Diff, or BeUI File Diff) with drawer border, radius & background.",
                preview: "chatcn_tool_file_edit",
                controls: &[
                    cards_ctrl(
                        "components.chat_page.diff_style",
                        "File Diff Drawer Component",
                        "ChatCN diff drawer, Assistant-UI Code/Reviewable Diff, BeUI Pro Diff, KokonutUI Diff, or BeUI File Diff viewer.",
                        OPT_DIFF_STYLE_CHATCN,
                    ),
                    surface_chrome("components.chat_page.component_chrome.file_diff"),
                ],
            },
            StudioSubComponent {
                id: "chatcn_tool_file_read",
                group: "Specialized Tools",
                label: "Drawer: File Read & Write",
                description: "Expanded code preview drawer body shared by read_file and write_file calls showing line numbers, syntax gutter, and file contents.",
                preview: "chatcn_tool_file_read",
                controls: &[
                    cards_ctrl(
                        "components.chat_page.chatcn_tool_file_read_variant",
                        "File Drawer Layout",
                        "Syntax gutter preview, compact condensed lines, framed inset card, or plain unframed code.",
                        OPT_TOOL_FILE_READ_DRAWER,
                    ),
                    surface_chrome("components.chat_page.component_chrome.chatcn_tool_file_read"),
                ],
            },
            StudioSubComponent {
                id: "chatcn_tool_web_search",
                group: "Specialized Tools",
                label: "Drawer: Web Search & Fetch",
                description: "Expanded drawer body for zsearch, web_search, and web_fetch calls (ChatCN Search Results, Assistant-UI Web Search, or RareUI Web Search) with drawer border, radius & background.",
                preview: "chatcn_tool_web_search",
                controls: &[
                    cards_ctrl(
                        "components.chat_page.chatcn_tool_web_search_variant",
                        "Web Search Drawer Component",
                        "ChatCN Web Search drawer, Assistant-UI Web Search, or RareUI animated globe & source cards.",
                        OPT_CHATCN_WEB_SEARCH_VARIANT,
                    ),
                    surface_chrome("components.chat_page.component_chrome.chatcn_tool_web_search"),
                ],
            },
            StudioSubComponent {
                id: "chatcn_tool_search_code",
                group: "Specialized Tools",
                label: "Drawer: Search Code",
                description: "Expanded match-list drawer body for grep / search_files displaying matched file paths and line highlights.",
                preview: "chatcn_tool_search_code",
                controls: &[
                    cards_ctrl(
                        "components.chat_page.chatcn_tool_search_code_variant",
                        "Search Drawer Layout",
                        "Grouped file matches, compact match list, framed cards, or plain unframed results.",
                        OPT_TOOL_SEARCH_CODE_DRAWER,
                    ),
                    surface_chrome("components.chat_page.component_chrome.chatcn_tool_search_code"),
                ],
            },
            StudioSubComponent {
                id: "chatcn_tool_browser",
                group: "Specialized Tools",
                label: "Drawer: Browser / Computer Use",
                description: "Expanded step timeline & viewport drawer body for zbrowser and zcrawl navigation runs.",
                preview: "chatcn_tool_browser",
                controls: &[
                    cards_ctrl(
                        "components.chat_page.chatcn_tool_browser_variant",
                        "Browser Drawer Layout",
                        "Action timeline & viewport, compact step trail, framed browser card, or plain unframed log.",
                        OPT_TOOL_BROWSER_DRAWER,
                    ),
                    surface_chrome("components.chat_page.component_chrome.chatcn_tool_browser"),
                ],
            },
            StudioSubComponent {
                id: "chatcn_tool_fallback",
                group: "Specialized Tools",
                label: "Drawer: Memory, MCP & Generic Tools",
                description: "Expanded structured I/O drawer body shared by memory updates, MCP server calls, knowledge graph queries, and custom domain tools.",
                preview: "chatcn_tool_fallback",
                controls: &[
                    cards_ctrl(
                        "components.chat_page.chatcn_tool_fallback_variant",
                        "Generic Drawer Layout",
                        "Structured summary, compact key-value rows, framed I/O card, or plain unframed block.",
                        OPT_TOOL_FALLBACK_DRAWER,
                    ),
                    surface_chrome("components.chat_page.component_chrome.chatcn_tool_fallback"),
                ],
            },
            StudioSubComponent {
                id: "chatcn_changed_files",
                group: "Specialized Tools",
                label: "Changed Files & File Tree",
                description: "End-of-turn modified file manifest (ChatCN Card/Plain) or shadcn/ui AI Elements interactive File Tree.",
                preview: "chatcn_changed_files",
                controls: &[
                    toggle_ctrl(
                        "components.chat_page.chatcn_show_changed_files",
                        "Show Turn Changed Files Manifest",
                        "Display a modified-files summary on turns where Zenko edited or created files.",
                    ),
                    cards_ctrl(
                        "components.chat_page.chatcn_changed_files_placement",
                        "Changed Files Placement",
                        "Fold inside Agent Activity like a tool call (Default), render below Markdown, or hide.",
                        OPT_TURN_ARTIFACT_PLACEMENT,
                    ),
                    cards_ctrl(
                        "components.chat_page.chatcn_changed_files_variant",
                        "Changed Files Style",
                        "ChatCN Card with diff bars, ChatCN Plain list, or shadcn/ui AI Elements File Tree.",
                        OPT_CHATCN_CHANGED_FILES_VARIANT,
                    ),
                    surface_chrome("components.chat_page.component_chrome.chatcn_changed_files"),
                ],
            },
            StudioSubComponent {
                id: "chatcn_test_results",
                group: "Specialized Tools",
                label: "Test Results",
                description: "Structured unit & integration test run report (ChatCN or shadcn/ui AI Elements Test Results).",
                preview: "chatcn_test_results",
                controls: &[
                    cards_ctrl(
                        "components.chat_page.chatcn_test_results_variant",
                        "Test Results Style",
                        "ChatCN interactive test suite, shadcn/ui AI Elements progress summary, or compact strip.",
                        OPT_CHATCN_TEST_RESULTS_VARIANT,
                    ),
                    surface_chrome("components.chat_page.component_chrome.chatcn_test_results"),
                ],
            },
            StudioSubComponent {
                id: "chatcn_stack_trace",
                group: "Specialized Tools",
                label: "Stack Trace",
                description: "Clean collapsible error & stack frame inspector (ChatCN Card/Compact or shadcn/ui AI Elements Stack Trace).",
                preview: "chatcn_stack_trace",
                controls: &[
                    cards_ctrl(
                        "components.chat_page.chatcn_stack_trace_variant",
                        "Stack Trace Style",
                        "ChatCN Card, ChatCN Compact, or shadcn/ui AI Elements Stack Trace.",
                        OPT_CHATCN_STACK_TRACE_VARIANT,
                    ),
                    surface_chrome("components.chat_page.component_chrome.chatcn_stack_trace"),
                ],
            },

            // ── Group 7: Planning, Agents & Git ──────────────────────────────
            StudioSubComponent {
                id: "chatcn_plan",
                group: "Planning, Agents & Git",
                label: "Plan",
                description: "Structured execution plan card (ChatCN Plan or shadcn/ui AI Elements Plan with streaming shimmer).",
                preview: "chatcn_plan",
                controls: &[
                    toggle_ctrl(
                        "components.chat_page.chatcn_show_plan",
                        "Show Execution Plans",
                        "Include structured agent execution plans in turns.",
                    ),
                    cards_ctrl(
                        "components.chat_page.chatcn_plan_placement",
                        "Execution Plan Placement",
                        "Fold inside Agent Activity like a tool call (Default), render below Markdown, or hide.",
                        OPT_TURN_ARTIFACT_PLACEMENT,
                    ),
                    cards_ctrl(
                        "components.chat_page.chatcn_plan_variant",
                        "Plan Component",
                        "ChatCN Plan or shadcn/ui AI Elements collapsible Plan card.",
                        OPT_CHATCN_PLAN_VARIANT,
                    ),
                    surface_chrome("components.chat_page.component_chrome.chatcn_plan"),
                ],
            },
            StudioSubComponent {
                id: "chatcn_clarification_trace",
                group: "Planning, Agents & Git",
                label: "User Input & Q&A Trace",
                description: "Controls how answered clarifications (`ask_user`), plan approvals, and brainstorm specs appear inside Agent Activity instead of cluttering chat Markdown.",
                preview: "chatcn_clarification_trace",
                controls: &[
                    cards_ctrl(
                        "components.chat_page.chatcn_clarification_trace_style",
                        "Answered Q&A Trace Style",
                        "How answered questions and user inputs render inside the Agent Activity trace.",
                        OPT_CHATCN_CLARIFICATION_TRACE_STYLE,
                    ),
                    cards_ctrl(
                        "components.chat_page.chatcn_brainstorm_placement",
                        "Brainstorm Spec Placement",
                        "Fold architectural brainstorm specs inside Agent Activity (Default), render below Markdown, or hide.",
                        OPT_TURN_ARTIFACT_PLACEMENT,
                    ),
                    surface_chrome("components.chat_page.component_chrome.chatcn_clarification_trace"),
                ],
            },
            StudioSubComponent {
                id: "chatcn_handoff",
                group: "Planning, Agents & Git",
                label: "Handoff",
                description: "Agent-to-agent delegation connector showing source, target specialist, reason, and passed context.",
                preview: "chatcn_handoff",
                controls: &[
                    toggle_ctrl(
                        "components.chat_page.chatcn_show_subagents",
                        "Show Agent Handoffs",
                        "Display ChatCN Handoff connectors when orchestrating specialist agents.",
                    ),
                    cards_ctrl(
                        "components.chat_page.chatcn_handoff_variant",
                        "Handoff Connector Style",
                        "Structured banner, compact transfer pill, accent rail step, or minimal inline rule.",
                        OPT_CHATCN_HANDOFF_VARIANT,
                    ),
                    surface_chrome("components.chat_page.component_chrome.chatcn_handoff"),
                ],
            },
            StudioSubComponent {
                id: "chatcn_agent_card",
                group: "Planning, Agents & Git",
                label: "Agent Card",
                description: "Specialist agent profile card showing monogram, active model, tool capabilities, and live status badge.",
                preview: "chatcn_agent_card",
                controls: &[cards_ctrl(
                    "components.chat_page.chatcn_agent_card_variant",
                    "Agent Card Variant",
                    "Full profile card or compact horizontal strip.",
                    OPT_CHATCN_AGENT_CARD_VARIANT,
                ),
                    surface_chrome("components.chat_page.component_chrome.chatcn_agent_card"),
                ],
            },
            StudioSubComponent {
                id: "chatcn_commit_card",
                group: "Planning, Agents & Git",
                label: "Commit Card",
                description: "Structured git commit receipt (ChatCN CommitCard or shadcn/ui AI Elements Commit).",
                preview: "chatcn_commit_card",
                controls: &[
                    toggle_ctrl(
                        "components.chat_page.chatcn_show_commit_cards",
                        "Show Commit Cards",
                        "Render git commit tool outputs as structured commit receipts.",
                    ),
                    cards_ctrl(
                        "components.chat_page.chatcn_commit_variant",
                        "Commit Component",
                        "ChatCN CommitCard or shadcn/ui AI Elements collapsible Commit.",
                        OPT_CHATCN_COMMIT_VARIANT,
                    ),
                    surface_chrome("components.chat_page.component_chrome.chatcn_commit_card"),
                ],
            },
            StudioSubComponent {
                id: "chatcn_retrieved_chunks",
                group: "Planning, Agents & Git",
                label: "Retrieved Context Chunks",
                description: "RAG / Knowledge Graph retrieval inspector displaying matched document chunks, relevance scores, and source paths.",
                preview: "chatcn_retrieved_chunks",
                controls: &[
                    cards_ctrl(
                        "components.chat_page.chatcn_retrieved_chunks_variant",
                        "Chunk Ordering & Density",
                        "Sort by relevance score, original retrieval order, or compact 2-line passages.",
                        OPT_CHATCN_RETRIEVED_CHUNKS_VARIANT,
                    ),
                    surface_chrome("components.chat_page.component_chrome.chatcn_retrieved_chunks"),
                ],
            },
            StudioSubComponent {
                id: "chatcn_background_run",
                group: "Planning, Agents & Git",
                label: "Background Run Status",
                description: "Live background daemon & subagent status (ChatCN Card/Row or shadcn/ui AI Elements Queue).",
                preview: "chatcn_background_run",
                controls: &[
                    cards_ctrl(
                        "components.chat_page.chatcn_background_run_variant",
                        "Background Run Style",
                        "ChatCN progress card, dense row item, or shadcn/ui AI Elements Queue.",
                        OPT_CHATCN_BACKGROUND_RUN_VARIANT,
                    ),
                    surface_chrome("components.chat_page.component_chrome.chatcn_background_run"),
                ],
            },

            // ── Group 8: Notices, Memory & Telemetry ─────────────────────────
            StudioSubComponent {
                id: "chatcn_memory_chip",
                group: "Notices, Memory & Telemetry",
                label: "Turn Activity, Skills & Memory Badges",
                description: "Move Turn Activity (Skills, Workflows, Memory, Knowledge Graph, Research Vault) between Header and Footer with full badge styling.",
                preview: "chatcn_memory_chip",
                controls: &[
                    cards_ctrl(
                        "components.chat_page.activity_badges_position",
                        "Turn Activity Placement (Header / Footer)",
                        "Place Turn Activity badges in the Header row, Under Header, Above Footer, Below Footer, or Hidden.",
                        OPT_ACTIVITY_BADGES_POSITION,
                    ),
                    cards_ctrl(
                        "components.chat_page.chatcn_memory_chip_variant",
                        "Badge Style",
                        "ChatCN MemoryChip, Assistant-UI Turn Activity Chips, BeUI Animated Badges, soft accent pill, hairline outline, or split tag.",
                        OPT_CHATCN_MEMORY_CHIP_VARIANT,
                    ),
                    toggle_ctrl(
                        "components.chat_page.show_skill_badges",
                        "Show Skills Loaded / Updated Badges",
                        "Display `skill:` badges when Zenko loads, creates, patches, or approves skills during a turn.",
                    ),
                    toggle_ctrl(
                        "components.chat_page.show_workflow_badges",
                        "Show Workflows & Loops Used Badges",
                        "Display `workflow:` and `loop:` badges when Zenko executes workflows, goal loops, or ZPowers phases.",
                    ),
                    toggle_ctrl(
                        "components.chat_page.chatcn_show_memory_chips",
                        "Show Memory Updated Badges",
                        "Display recalled & saved `memory:` badges when Zenko reads or updates long-term memory.",
                    ),
                    toggle_ctrl(
                        "components.chat_page.show_graph_badges",
                        "Show Knowledge Graph & Brain Badges",
                        "Display `graph:` / `brain:` / `wiki:` badges when Zenko queries or updates the Knowledge Graph.",
                    ),
                    toggle_ctrl(
                        "components.chat_page.show_vault_badges",
                        "Show Research Vault & Host Badges",
                        "Display `vault:` and `host:` badges when research dossiers or desktop tools are used.",
                    ),
                    toggle_ctrl(
                        "components.chat_page.chatcn_show_brainstorm_cards",
                        "Show Brainstorm Spec Cards",
                        "Render recorded architectural brainstorm specs inline inside assistant turns.",
                    ),
                    surface_chrome("components.chat_page.component_chrome.chatcn_memory_chip"),
                ],
            },
            StudioSubComponent {
                id: "chatcn_cost_display",
                group: "Notices, Memory & Telemetry",
                label: "Cost Display",
                description: "Tabular token & USD cost display with expandable input/cache/output breakdown.",
                preview: "chatcn_cost_display",
                controls: &[
                    toggle_ctrl(
                        "components.chat_page.chatcn_show_cost_display",
                        "Show Turn Cost Display",
                        "Display token & USD cost breakdown next to assistant turns.",
                    ),
                    cards_ctrl(
                        "components.chat_page.chatcn_cost_variant",
                        "Cost Display Variant",
                        "Quiet inline message readout or expandable run-level breakdown pill.",
                        OPT_CHATCN_COST_VARIANT,
                    ),
                    surface_chrome("components.chat_page.component_chrome.chatcn_cost_display"),
                ],
            },
            StudioSubComponent {
                id: "chatcn_system_notice",
                group: "Notices, Memory & Telemetry",
                label: "System Notice",
                description: "Subtle inline notice or @beui/alert card for context compaction, session state updates, and mode changes.",
                preview: "chatcn_system_notice",
                controls: &[
                    cards_ctrl(
                        "components.chat_page.chatcn_system_notice_variant",
                        "Notice Style",
                        "ChatCN inline SystemNotice or @beui/alert spring-entering semantic card.",
                        OPT_CHATCN_SYSTEM_NOTICE_VARIANT,
                    ),
                    toggle_ctrl(
                        "components.chat_page.chatcn_show_system_notices",
                        "Show System Notices",
                        "Display inline SystemNotice banners for session & compaction events.",
                    ),
                    surface_chrome("components.chat_page.component_chrome.chatcn_system_notice"),
                ],
            },
            StudioSubComponent {
                id: "chatcn_safety_notice",
                group: "Notices, Memory & Telemetry",
                label: "Safety Notice",
                description: "Calm policy, guard, or denied-action notice (ChatCN SafetyNotice or @beui/alert).",
                preview: "chatcn_safety_notice",
                controls: &[
                    cards_ctrl(
                        "components.chat_page.chatcn_safety_notice_variant",
                        "Safety Notice Style",
                        "ChatCN SafetyNotice card or @beui/alert spring-entering warning card.",
                        OPT_CHATCN_SAFETY_NOTICE_VARIANT,
                    ),
                    toggle_ctrl(
                        "components.chat_page.chatcn_show_safety_notices",
                        "Show Safety Notices",
                        "Display SafetyNotice cards when Zenko Shield or a safety policy blocks an action.",
                    ),
                    surface_chrome("components.chat_page.component_chrome.chatcn_safety_notice"),
                ],
            },
            StudioSubComponent {
                id: "chatcn_agent_notification",
                group: "Notices, Memory & Telemetry",
                label: "Agent Notification",
                description: "Non-intrusive floating notification card or @beui/animated-toast-stack for completed background subagents and long-running tasks.",
                preview: "chatcn_agent_notification",
                controls: &[
                    cards_ctrl(
                        "components.chat_page.chatcn_agent_notification_variant",
                        "Notification Style",
                        "ChatCN AgentNotification card or @beui/animated-toast-stack interactive toast stack.",
                        OPT_CHATCN_AGENT_NOTIFICATION_VARIANT,
                    ),
                    toggle_ctrl(
                        "components.chat_page.chatcn_show_agent_notifications",
                        "Enable Agent Notifications",
                        "Show AgentNotification cards when background jobs or subagents complete.",
                    ),
                    surface_chrome("components.chat_page.component_chrome.chatcn_agent_notification"),
                ],
            },
        ],
    },

    // ─── 2. LEFT MENUBAR ───────────────────────────────────────────────────────
    StudioCategory {
        id: "left_menubar",
        label: "Left Menubar",
        description: "Left chat sidebar frame, borders, corners, backgrounds, collapsed rail, New Chat CTA, and chat/project rows.",
        preview: "left_menubar",
        sub_components: &[
            StudioSubComponent {
                id: "sidebar_frame",
                group: "Sidebar Container",
                label: "Sidebar Frame",
                description: "Container geometry, border, corner radius, and background for the expanded left menubar.",
                preview: "left_menubar",
                controls: &[
                    cards_ctrl(
                        "components.left_menubar.frame_style",
                        "Sidebar Frame Layout",
                        "Flush panel, detached floating card, compact rail, animated nav, or frosted responsive sidebar.",
                        OPT_SIDEBAR_FRAME,
                    ),
                    surface_chrome("components.chat_page.component_chrome.sidebar_frame"),
                ],
            },
            StudioSubComponent {
                id: "sidebar_collapsed_rail",
                group: "Sidebar Container",
                label: "Collapsed Rail",
                description: "Compact icon rail style, border, corner radius, and background shown when the left sidebar is collapsed.",
                preview: "left_menubar_collapsed",
                controls: &[
                    cards_ctrl(
                        "components.left_menubar.collapsed_rail_style",
                        "Collapsed Rail Style",
                        "Floating icon rail, flush edge rail, or minimal corner toggle when sidebar is collapsed.",
                        OPT_COLLAPSED_RAIL_STYLE,
                    ),
                    surface_chrome("components.chat_page.component_chrome.sidebar_collapsed_rail"),
                ],
            },
            StudioSubComponent {
                id: "new_session_btn",
                group: "Sidebar Content",
                label: "New Chat CTA",
                description: "Visual emphasis of the primary New Chat button.",
                preview: "left_menubar",
                controls: &[cards_ctrl(
                    "components.left_menubar.new_session_style",
                    "CTA Variant",
                    "Inherits global accent and corner radius.",
                    OPT_NEW_SESSION,
                ),
                    surface_chrome("components.chat_page.component_chrome.new_session_btn"),
                ],
            },
            StudioSubComponent {
                id: "session_items",
                group: "Sidebar Content",
                label: "Chat Rows & Folders",
                description: "Active chat highlight, inline chat search, collapsible Projects folders, and row metadata.",
                preview: "left_menubar",
                controls: &[
                    cards_ctrl(
                        "components.left_menubar.session_item_style",
                        "Active Row Style",
                        "How the currently open conversation is highlighted.",
                        OPT_SESSION_ITEM,
                    ),
                    toggle_ctrl(
                        "components.left_menubar.show_search",
                        "Show Chat Search Box",
                        "Display instant fuzzy + FTS conversation search below New Chat.",
                    ),
                    toggle_ctrl(
                        "components.left_menubar.show_projects",
                        "Show Projects Folders",
                        "Organize conversations into collapsible project folders with icons.",
                    ),
                    toggle_ctrl(
                        "components.left_menubar.show_chat_timestamps",
                        "Show Relative Timestamps on Rows",
                        "Display subtle updated-time metadata beneath chat titles.",
                    ),
                    surface_chrome("components.chat_page.component_chrome.session_items"),
                ],
            },
        ],
    },

    // ─── 3. RIGHT DOCK ─────────────────────────────────────────────────────────
    StudioCategory {
        id: "right_menubar",
        label: "Right Dock",
        description: "Right floating workspace dock shell, borders, corners, backgrounds, active view indicator, and pinned quick controls.",
        preview: "right_menubar",
        sub_components: &[
            StudioSubComponent {
                id: "dock_shell",
                group: "Dock Container",
                label: "Dock Shell",
                description: "Shell geometry, border, corner radius, and background for the right floating workspace dock.",
                preview: "right_menubar",
                controls: &[
                    cards_ctrl(
                        "components.right_menubar.dock_style",
                        "Dock Shell Style",
                        "Floating capsule, attached rail, frosted glass, vertical tooltip dock, or minimal strip.",
                        OPT_DOCK_SHELL,
                    ),
                    surface_chrome("components.chat_page.component_chrome.dock_shell"),
                ],
            },
            StudioSubComponent {
                id: "dock_indicator",
                group: "Dock Container",
                label: "Active View Indicator",
                description: "Spring-animated highlight style, border, corner radius, and background marking the active workspace view.",
                preview: "right_menubar",
                controls: &[
                    cards_ctrl(
                        "components.right_menubar.active_indicator",
                        "Active View Indicator",
                        "Spring-animated highlight marking the active workspace view.",
                        OPT_DOCK_INDICATOR,
                    ),
                    surface_chrome("components.chat_page.component_chrome.dock_indicator"),
                ],
            },
            StudioSubComponent {
                id: "dock_quick_controls",
                group: "Dock Actions",
                label: "Dock Quick Controls",
                description: "Toggle Incognito Chat, Global Fuzzy Search (⌘K), or pin ZMode / Execution Policy into the right dock.",
                preview: "right_menubar",
                controls: &[
                    toggle_ctrl(
                        "components.right_menubar.show_mode_toggle",
                        "Show Temporary / Incognito Chat Button",
                        "Pin a 1-click Incognito / Temporary Chat mode button inside the right dock.",
                    ),
                    toggle_ctrl(
                        "components.right_menubar.show_search_button",
                        "Show Global Quick Search (⌘K)",
                        "Pin a 1-click fuzzy search button in the right dock.",
                    ),
                    toggle_ctrl(
                        "components.right_menubar.show_zmode_control",
                        "Pin ZMode Switcher",
                        "Pin a quick ZMode selector inside the right dock.",
                    ),
                    toggle_ctrl(
                        "components.right_menubar.show_policy_control",
                        "Pin Execution Policy",
                        "Pin an Execution Policy selector inside the right dock.",
                    ),
                    surface_chrome("components.chat_page.component_chrome.dock_quick_controls"),
                ],
            },
        ],
    },

    // ─── 3b. GLOBAL PREVIEW SIDEBAR ────────────────────────────────────────────
    StudioCategory {
        id: "preview_sidebar",
        label: "Preview Sidebar",
        description: "Global right-side multi-tab live preview sidebar for PDFs, PowerPoint decks, Word docs, spreadsheets, Markdown, code, images, and live websites.",
        preview: "preview_sidebar",
        sub_components: &[
            StudioSubComponent {
                id: "preview_sidebar_shell",
                group: "Sidebar Shell & Layout",
                label: "Preview Shell & Width",
                description: "Outer panel geometry, default split width, transition animation, and surface chrome overrides for the global preview sidebar.",
                preview: "preview_sidebar",
                controls: &[
                    cards_ctrl(
                        "components.preview_sidebar.shell_style",
                        "Panel Shell Style",
                        "Attached split panel, floating sheet, frosted glass, or minimal canvas.",
                        OPT_PREVIEW_SIDEBAR_SHELL,
                    ),
                    cards_ctrl(
                        "components.preview_sidebar.width_preset",
                        "Default Split Width",
                        "Compact (38%), Balanced (46%), or Wide (56%) desktop split width.",
                        OPT_PREVIEW_SIDEBAR_WIDTH,
                    ),
                    cards_ctrl(
                        "components.preview_sidebar.animation_style",
                        "Open & Close Transition",
                        "Smooth width glide, spring snap, crisp fade, or instant.",
                        OPT_PREVIEW_SIDEBAR_ANIMATION,
                    ),
                    surface_chrome("components.chat_page.component_chrome.preview_sidebar"),
                ],
            },
            StudioSubComponent {
                id: "preview_sidebar_tabs",
                group: "Tabs & Reader",
                label: "Tabs & Page Badges",
                description: "Multi-tab header presentation, page/slide badge style, and quick-open (+) tab controls.",
                preview: "preview_sidebar",
                controls: &[
                    cards_ctrl(
                        "components.preview_sidebar.tab_style",
                        "Tab Bar Style",
                        "Rounded pill tabs, underline tabs, minimal text tabs, or compact mono chips.",
                        OPT_PREVIEW_SIDEBAR_TAB_STYLE,
                    ),
                    cards_ctrl(
                        "components.preview_sidebar.page_badge_style",
                        "Slide / Page Counter Badge",
                        "Floating frosted pill, minimal corner counter, or hidden.",
                        OPT_PREVIEW_SIDEBAR_PAGE_BADGE,
                    ),
                    toggle_ctrl(
                        "components.preview_sidebar.show_open_new_tab_button",
                        "Show Quick-Open (+) Tab Button",
                        "Display the + button in the tab bar to open any website URL or workspace/Hub file in a new tab.",
                    ),
                    surface_chrome("components.chat_page.component_chrome.preview_sidebar_tabs"),
                ],
            },
            StudioSubComponent {
                id: "preview_sidebar_behavior",
                group: "Global Integration",
                label: "Toolbar, Dock & Links",
                description: "Customize the preview action bar chrome plus automatic right-dock hiding, inline website preview triggers, and local file link routing.",
                preview: "preview_sidebar",
                controls: &[
                    toggle_ctrl(
                        "components.preview_sidebar.auto_hide_dock",
                        "Auto-Hide Right Dock While Open",
                        "Smoothly glide the floating right dock away whenever the Preview Sidebar is open.",
                    ),
                    toggle_ctrl(
                        "components.preview_sidebar.show_website_preview_trigger",
                        "Inline Website Side-Preview Icon",
                        "Add a quiet 1-click side-preview icon beside external https:// links in Chat Markdown.",
                    ),
                    toggle_ctrl(
                        "components.preview_sidebar.open_local_links_in_sidebar",
                        "Open Local Document Links in Sidebar",
                        "Open non-download local file links (.md, .pdf, .docx, .pptx, .xlsx, .csv, code) right in the Preview Sidebar.",
                    ),
                    surface_chrome("components.chat_page.component_chrome.preview_sidebar_toolbar"),
                ],
            },
        ],
    },

    // ─── 3c. WINDOW TOP BAR & ZOOM (DESKTOP SHELL) ────────────────────────────
    StudioCategory {
        id: "desktop_titlebar",
        label: "Window Top Bar",
        description: "Themed custom desktop window titlebar (Minimize, Maximize/Restore, Close, drag strip, and live zoom controls) plus independent Total App & Chat Page zoom.",
        preview: "desktop_titlebar",
        sub_components: &[
            StudioSubComponent {
                id: "desktop_titlebar_shell",
                group: "Titlebar Chrome & Controls",
                label: "Top Bar & Window Controls",
                description: "Customize the desktop app top bar surface, height, control placement (left/right), button style, brand emblem, and independent surface chrome.",
                preview: "desktop_titlebar",
                controls: &[
                    cards_ctrl(
                        "components.desktop_titlebar.layout_mode",
                        "Top Bar Mode",
                        "Pinned full top bar, auto-hide on top-edge hover, or hide full top bar and place minimal controls in the Left Menubar top.",
                        OPT_DESKTOP_TITLEBAR_LAYOUT_MODE,
                    ),
                    cards_ctrl(
                        "components.desktop_titlebar.style",
                        "Top Bar Surface Style",
                        "Seamless minimal canvas, elevated surface bar, frosted glass, or accent hairline.",
                        OPT_DESKTOP_TITLEBAR_STYLE,
                    ),
                    cards_ctrl(
                        "components.desktop_titlebar.controls_style",
                        "Window Control Button Style",
                        "Minimal monochrome icons, soft pills, bordered keys, accent close, or theme-matched dots.",
                        OPT_DESKTOP_TITLEBAR_CONTROLS_STYLE,
                    ),
                    cards_ctrl(
                        "components.desktop_titlebar.controls_side",
                        "Window Controls Placement",
                        "Place Minimize / Maximize / Close on the right (Linux/Windows) or left (macOS).",
                        OPT_DESKTOP_TITLEBAR_CONTROLS_SIDE,
                    ),
                    StudioControl {
                        path: "components.desktop_titlebar.height_px",
                        label: "Top Bar Height",
                        description: "Vertical thickness of the frameless desktop window titlebar.",
                        kind: ControlKind::Range,
                        options: &[],
                        min: Some(28.0),
                        max: Some(46.0),
                        step: Some(2.0),
                        unit: "px",
                    },
                    toggle_ctrl(
                        "components.desktop_titlebar.show_logo",
                        "Show Kitsune Logo",
                        "Display the theme-adaptive Kitsune emblem icon in the top bar (turn off to hide logo).",
                    ),
                    toggle_ctrl(
                        "components.desktop_titlebar.show_title",
                        "Show \"Zenko\" Title",
                        "Display the Zenko brand wordmark text in the top bar (turn off to hide title).",
                    ),
                    toggle_ctrl(
                        "components.desktop_titlebar.show_active_context",
                        "Show Active Chat / View Title",
                        "Display the active conversation or workspace view name centered in the drag strip.",
                    ),
                    toggle_ctrl(
                        "components.desktop_titlebar.show_zoom_controls",
                        "Show Quick Zoom Controls",
                        "Pin compact `- 100% +` zoom buttons inside the top bar for 1-click scaling.",
                    ),
                    cards_ctrl(
                        "components.desktop_titlebar.zoom_style",
                        "Top Bar Zoom Button Style",
                        "Choose Bordered Pill, Borderless, Soft Capsule, Quiet Ghost, or Segmented Micro style for the top bar zoom control.",
                        OPT_DESKTOP_TITLEBAR_ZOOM_STYLE,
                    ),
                    cards_ctrl(
                        "components.desktop_titlebar.window_border_style",
                        "Window Outer Border",
                        "Transparent borderless rounded corners by default, or sync a subtle hairline outer border to your active theme.",
                        OPT_DESKTOP_WINDOW_BORDER_STYLE,
                    ),
                    toggle_ctrl(
                        "components.desktop_titlebar.show_in_browser",
                        "Show Top Bar in Browser Too",
                        "Keep the themed Zenko top bar visible when opened in a regular browser (always shown in Zenko Desktop).",
                    ),
                    surface_chrome("components.chat_page.component_chrome.desktop_titlebar"),
                ],
            },
            StudioSubComponent {
                id: "desktop_zoom_scale",
                group: "Viewport & Zoom",
                label: "App & Chat Page Zoom",
                description: "Tune Total App Zoom (native desktop WebView scaling like browser 120%) and independent Chat Page Zoom.",
                preview: "display_zoom",
                controls: &[
                    StudioControl {
                        path: "layout.app_zoom_percent",
                        label: "Total App Zoom",
                        description: "Scales the entire desktop app or browser workspace (75%–150%; 120% matches browser 120% zoom).",
                        kind: ControlKind::Range,
                        options: &[],
                        min: Some(75.0),
                        max: Some(150.0),
                        step: Some(5.0),
                        unit: "%",
                    },
                    StudioControl {
                        path: "layout.chat_zoom_percent",
                        label: "Chat Page Zoom",
                        description: "Independent zoom scale for Chat messages, markdown prose, artifacts, and composer (80%–150%).",
                        kind: ControlKind::Range,
                        options: &[],
                        min: Some(80.0),
                        max: Some(150.0),
                        step: Some(5.0),
                        unit: "%",
                    },
                    surface_chrome("components.chat_page.component_chrome.desktop_zoom_pill"),
                ],
            },
        ],
    },

    // ─── 4. FOUNDATION & PRIMITIVES ────────────────────────────────────────────
    StudioCategory {
        id: "foundation",
        label: "Foundation & Primitives",
        description: "Interactive UI primitives — scrollbars, buttons, tabs, accordions, links, motion, alerts, toasts, tooltips, and dialogs.",
        preview: "buttons",
        sub_components: &[
            StudioSubComponent {
                id: "scrollbars_style",
                group: "Scrollbars & Motion",
                label: "Global Scrollbars (Vertical & Horizontal)",
                description: "Unified vertical & horizontal scrollbar style, color, thickness, vertical thumb height, and horizontal pill width applied across the entire website (code blocks, tables, chat, sidebar, settings, studio, menus — excluding Right Dock).",
                preview: "scrollbars_progress",
                controls: &[
                    cards_ctrl(
                        "surface.scrollbar_style",
                        "Scrollbar Style",
                        "Global scrollbar opacity and hairline treatment across the entire website.",
                        OPT_SCROLLBAR_STYLE,
                    ),
                    cards_ctrl(
                        "surface.scrollbar_color",
                        "Scrollbar Color",
                        "Choose Theme Accent, Muted Neutral, Foreground, Border Strong, or Custom Hex tint for every global scrollbar.",
                        OPT_SCROLLBAR_COLOR,
                    ),
                    StudioControl {
                        path: "surface.scrollbar_width_px",
                        label: "Scrollbar Thickness",
                        description: "Exact pixel thickness for global vertical & horizontal scrollbars (2px ultra-thin to 12px tactile).",
                        kind: ControlKind::Range,
                        options: &[],
                        min: Some(2.0),
                        max: Some(12.0),
                        step: Some(1.0),
                        unit: "px",
                    },
                    StudioControl {
                        path: "surface.scrollbar_thumb_height_px",
                        label: "Vertical Scrollbar Thumb Height",
                        description: "Exact vertical pill thumb height across the entire website (10px ultra-compact to 64px classic).",
                        kind: ControlKind::Range,
                        options: &[],
                        min: Some(10.0),
                        max: Some(64.0),
                        step: Some(2.0),
                        unit: "px",
                    },
                    StudioControl {
                        path: "surface.scrollbar_horizontal_thumb_width_px",
                        label: "Horizontal Scrollbar Thumb Width",
                        description: "Exact compact horizontal pill thumb width for code blocks, tables, and command strips (16px compact to 120px wide).",
                        kind: ControlKind::Range,
                        options: &[],
                        min: Some(16.0),
                        max: Some(120.0),
                        step: Some(4.0),
                        unit: "px",
                    },
                    toggle_ctrl(
                        "motion.smooth_scroll",
                        "Smooth Scroll Inertia",
                        "Enable Lenis inertia smooth scrolling on scrollable views.",
                    ),
                    surface_chrome("components.chat_page.component_chrome.scrollbars"),
                ],
            },
            StudioSubComponent {
                id: "scroll_effects",
                group: "Scrollbars & Motion",
                label: "Smooth Scroll & Reveal",
                description: "BeUI Smooth Scroll, BeUI Scroll Reveal, fade masks, and scroll progress meters.",
                preview: "scrollbars_progress",
                controls: &[
                    cards_ctrl(
                        "surface.scroll_indicator",
                        "Scroll Effect & Indicator",
                        "Choose BeUI Smooth Scroll, BeUI Scroll Reveal, fade masks, or scroll progress meters.",
                        OPT_SCROLL_INDICATOR,
                    ),
                    surface_chrome("components.chat_page.component_chrome.scroll_container"),
                ],
            },
            StudioSubComponent {
                id: "buttons",
                group: "Controls & Disclosure",
                label: "Buttons & Geometry",
                description: "Global primary & secondary button style, shape, sizing, and press physics.",
                preview: "buttons",
                controls: &[
                    StudioControl {
                        path: "buttons.style",
                        label: "Button Style",
                        description: "Surface treatment strictly inheriting global primary color.",
                        kind: ControlKind::Cards,
                        options: OPT_BTN_STYLE,
                        min: None,
                        max: None,
                        step: None,
                        unit: "",
                    },
                    StudioControl {
                        path: "buttons.shape",
                        label: "Button Shape",
                        description: "Corner geometry across primary & secondary buttons.",
                        kind: ControlKind::Cards,
                        options: OPT_BTN_SHAPE,
                        min: None,
                        max: None,
                        step: None,
                        unit: "",
                    },
                    StudioControl {
                        path: "buttons.size",
                        label: "Button Size",
                        description: "Global button padding scale.",
                        kind: ControlKind::Cards,
                        options: OPT_BTN_SIZE,
                        min: None,
                        max: None,
                        step: None,
                        unit: "",
                    },
                    StudioControl {
                        path: "buttons.motion",
                        label: "Hover & Press Motion",
                        description: "Tactile feedback on pointer interaction.",
                        kind: ControlKind::Cards,
                        options: OPT_BTN_MOTION,
                        min: None,
                        max: None,
                        step: None,
                        unit: "",
                    },
                    surface_chrome("components.chat_page.component_chrome.buttons"),
                ],
            },
            StudioSubComponent {
                id: "tabs_style",
                group: "Controls & Disclosure",
                label: "Tabs & Expandable Tabs",
                description: "Spring pills, BeUI Tabs, BeUI Expandable Tabs, segmented bars, and underlines with border, radius & background controls.",
                preview: "tabs_only",
                controls: &[
                    StudioControl {
                        path: "surface.tabs_variant",
                        label: "Tabs Style",
                        description: "Visual style for tabs across workspace views.",
                        kind: ControlKind::Cards,
                        options: OPT_TABS_VARIANT,
                        min: None,
                        max: None,
                        step: None,
                        unit: "",
                    },
                    surface_chrome("components.chat_page.component_chrome.tabs"),
                ],
            },
            StudioSubComponent {
                id: "animated_badges",
                group: "Controls & Disclosure",
                label: "Animated Badges",
                description: "BeUI Animated Badge with rolling status icons, minimal pills, or accent outlines with border, radius & background controls.",
                preview: "beui_animated_badge",
                controls: &[
                    cards_ctrl(
                        "surface.badge_style",
                        "Badge Style",
                        "Choose BeUI Animated Badge, minimal monochrome pill, or accent outline.",
                        OPT_BADGE_STYLE,
                    ),
                    surface_chrome("components.chat_page.component_chrome.animated_badge"),
                ],
            },
            StudioSubComponent {
                id: "checkbox_style",
                group: "Controls & Disclosure",
                label: "Checkboxes",
                description: "BeUI spring stroke-draw Checkbox, crisp square, or soft circle with border, radius & background controls.",
                preview: "beui_checkbox",
                controls: &[
                    cards_ctrl(
                        "surface.checkbox_style",
                        "Checkbox Style",
                        "Choose BeUI animated spring checkbox, crisp square, or soft circle.",
                        OPT_CHECKBOX_STYLE,
                    ),
                    surface_chrome("components.chat_page.component_chrome.checkbox"),
                ],
            },
            StudioSubComponent {
                id: "accordion_style",
                group: "Controls & Disclosure",
                label: "Accordions & FAQ",
                description: "Spring-grouped accordions, compact disclosure trees, or conversational FAQ bubbles.",
                preview: "accordion_only",
                controls: &[StudioControl {
                    path: "surface.accordion_style",
                    label: "Accordion Style",
                    description: "Disclosure presentation across Studio & FAQ panels.",
                    kind: ControlKind::Cards,
                    options: OPT_ACCORDION_STYLE,
                    min: None,
                    max: None,
                    step: None,
                    unit: "",
                },
                    surface_chrome("components.chat_page.component_chrome.accordion_style"),
                ],
            },
            StudioSubComponent {
                id: "motion_speed",
                group: "Motion & Theme Switch",
                label: "Motion & Theme Reveal",
                description: "Global spring responsiveness, Dark/Light View Transition reveal, and animated toggle icon.",
                preview: "theme_transition",
                controls: &[
                    StudioControl {
                        path: "motion.preset",
                        label: "Motion Speed",
                        description: "Global spring & transition responsiveness.",
                        kind: ControlKind::Cards,
                        options: OPT_MOTION,
                        min: None,
                        max: None,
                        step: None,
                        unit: "",
                    },
                    StudioControl {
                        path: "motion.theme_transition",
                        label: "Dark / Light Reveal Transition",
                        description: "View Transition reveal used when switching between Dark & Light mode.",
                        kind: ControlKind::Cards,
                        options: OPT_THEME_TRANSITION,
                        min: None,
                        max: None,
                        step: None,
                        unit: "",
                    },
                    StudioControl {
                        path: "motion.theme_toggle_icon",
                        label: "Theme Toggle Icon",
                        description: "Animated SVG Dark/Light switch icon rendered in the Dock & Studio header.",
                        kind: ControlKind::Cards,
                        options: OPT_THEME_TOGGLE_ICON,
                        min: None,
                        max: None,
                        step: None,
                        unit: "",
                    },
                    surface_chrome("components.chat_page.component_chrome.motion_speed"),
                ],
            },
            StudioSubComponent {
                id: "alerts_banners",
                group: "Overlays & Feedback",
                label: "Alert Banners",
                description: "BeUI Animated Alert, ChatCN System Notice, striped banners, or compact strips with border, radius & background controls.",
                preview: "alerts_only",
                controls: &[
                    StudioControl {
                        path: "surface.alert_style",
                        label: "Alert Banner Style",
                        description: "Visual style for workspace alert banners.",
                        kind: ControlKind::Cards,
                        options: OPT_ALERT_STYLE,
                        min: None,
                        max: None,
                        step: None,
                        unit: "",
                    },
                    surface_chrome("components.chat_page.component_chrome.alert"),
                ],
            },
            StudioSubComponent {
                id: "toasts",
                group: "Overlays & Feedback",
                label: "Toasts & Animated Toast Stack",
                description: "Notification toast visual style (including BeUI Animated Toast Stack), placement, and border, radius & background controls.",
                preview: "toasts",
                controls: &[
                    StudioControl {
                        path: "surface.toast_style",
                        label: "Toast Visual Style",
                        description: "Alert card, BeUI Animated Toast Stack, notification banner, memory pill, swipe stack, accent bar, or glass.",
                        kind: ControlKind::Cards,
                        options: OPT_TOAST_STYLE,
                        min: None,
                        max: None,
                        step: None,
                        unit: "",
                    },
                    StudioControl {
                        path: "surface.toast_position",
                        label: "Toast Placement",
                        description: "Choose where notifications anchor on screen (default: Top Center).",
                        kind: ControlKind::Cards,
                        options: OPT_TOAST_POSITION,
                        min: None,
                        max: None,
                        step: None,
                        unit: "",
                    },
                    surface_chrome("components.chat_page.component_chrome.toast"),
                ],
            },
            StudioSubComponent {
                id: "hover_hints",
                group: "Overlays & Feedback",
                label: "Tooltips & Hover Hints",
                description: "Surface, shape, entrance motion, and toggle for floating hover hints.",
                preview: "hover_hints",
                controls: &[
                    StudioControl {
                        path: "surface.tooltip_style",
                        label: "Tooltip Surface",
                        description: "Visual style of hover hints across dock, composer, and controls.",
                        kind: ControlKind::Cards,
                        options: OPT_TOOLTIP_STYLE,
                        min: None,
                        max: None,
                        step: None,
                        unit: "",
                    },
                    StudioControl {
                        path: "surface.tooltip_shape",
                        label: "Tooltip Shape",
                        description: "Corner silhouette of floating hover hints.",
                        kind: ControlKind::Cards,
                        options: OPT_TOOLTIP_SHAPE,
                        min: None,
                        max: None,
                        step: None,
                        unit: "",
                    },
                    StudioControl {
                        path: "surface.tooltip_motion",
                        label: "Tooltip Animation",
                        description: "Entrance motion when hovering interactive controls.",
                        kind: ControlKind::Cards,
                        options: OPT_TOOLTIP_MOTION,
                        min: None,
                        max: None,
                        step: None,
                        unit: "",
                    },
                    StudioControl {
                        path: "surface.show_hover_hints",
                        label: "Enable Hover Hints",
                        description: "Show themed floating hints when hovering icons and meters.",
                        kind: ControlKind::Toggle,
                        options: &[],
                        min: None,
                        max: None,
                        step: None,
                        unit: "",
                    },
                    surface_chrome("components.chat_page.component_chrome.hover_hints"),
                ],
            },
            StudioSubComponent {
                id: "modals_style",
                group: "Overlays & Feedback",
                label: "Modals & Dialogs",
                description: "Dialog transitions, border, corner radius, and background for workspace dialogs.",
                preview: "modals_popovers_only",
                controls: &[
                    StudioControl {
                        path: "surface.modal_style",
                        label: "Modal Transition",
                        description: "Center-unfolding morph modal or classic scale dialog.",
                        kind: ControlKind::Cards,
                        options: OPT_MODAL_STYLE,
                        min: None,
                        max: None,
                        step: None,
                        unit: "",
                    },
                    surface_chrome("components.chat_page.component_chrome.modal"),
                ],
            },
            StudioSubComponent {
                id: "popovers_style",
                group: "Overlays & Feedback",
                label: "Popovers & Menu Animations",
                description: "Global menu & popover opening choreography (applied across Model Picker, ZMode, Permission Mode, Context Meter, Attachments & workspace menus) plus popover surface styling.",
                preview: "modals_popovers_only",
                controls: &[
                    cards_ctrl(
                        "surface.menu_open_animation",
                        "Global Menu & Popover Open Animation",
                        "Opening animation applied globally to Model Picker, ZMode, Permission Mode, Context Meter, Attachments, and all popovers.",
                        OPT_COMPOSER_MENU_ANIMATION,
                    ),
                    StudioControl {
                        path: "surface.popover_style",
                        label: "Popover Style",
                        description: "Gooey liquid, BeUI Popover, BeUI Morph Popover, or crisp floating card.",
                        kind: ControlKind::Cards,
                        options: OPT_POPOVER_STYLE,
                        min: None,
                        max: None,
                        step: None,
                        unit: "",
                    },
                    surface_chrome("components.chat_page.component_chrome.popover"),
                ],
            },
            StudioSubComponent {
                id: "command_palette_style",
                group: "Overlays & Feedback",
                label: "Command Palette (⌘K)",
                description: "Global fuzzy search & command launcher style, border, corner radius, and background.",
                preview: "modals_popovers_only",
                controls: &[
                    StudioControl {
                        path: "surface.command_palette_style",
                        label: "Command Palette (⌘K)",
                        description: "Choose CenterMorph or native-dialog Command Palette.",
                        kind: ControlKind::Cards,
                        options: OPT_COMMAND_PALETTE_STYLE,
                        min: None,
                        max: None,
                        step: None,
                        unit: "",
                    },
                    surface_chrome("components.chat_page.component_chrome.command_palette"),
                ],
            },
        ],
    },

    // ─── 5. WORKSPACE VIEWS ────────────────────────────────────────────────────
    StudioCategory {
        id: "workspace_views",
        label: "Workspace & Views",
        description: "Customize Dashboard analytics, Knowledge Graph Workbench, Automation schedules, Agent Roster, and Settings cards.",
        preview: "dashboard_layout",
        sub_components: &[
            StudioSubComponent {
                id: "dashboard_layout",
                group: "Dashboard",
                label: "Grid & Narrative Recap",
                description: "Grid cadence, widget kit (ECharts / Motion-Brew / Hybrid), and recap narrative style.",
                preview: "dashboard_layout",
                controls: &[
                    StudioControl {
                        path: "components.dashboard.layout",
                        label: "Dashboard Layout",
                        description: "Structural grid cadence across analytics charts & panels.",
                        kind: ControlKind::Cards,
                        options: OPT_DASHBOARD_LAYOUT,
                        min: None,
                        max: None,
                        step: None,
                        unit: "",
                    },
                    StudioControl {
                        path: "components.dashboard.widget_kit",
                        label: "Dashboard Widget Kit",
                        description: "Use Apache ECharts, Motion-Brew animated widgets, or Hybrid.",
                        kind: ControlKind::Cards,
                        options: OPT_DASHBOARD_WIDGET_KIT,
                        min: None,
                        max: None,
                        step: None,
                        unit: "",
                    },
                    StudioControl {
                        path: "components.dashboard.recap_style",
                        label: "Narrative Recap Style",
                        description: "RecapCard, Marker Highlight, or inline Stretchtext.",
                        kind: ControlKind::Cards,
                        options: OPT_DASHBOARD_RECAP_STYLE,
                        min: None,
                        max: None,
                        step: None,
                        unit: "",
                    },
                    StudioControl {
                        path: "components.dashboard.show_recap_card",
                        label: "Show Narrative Recap Card",
                        description: "Animated telemetry narrative & earned milestone badges.",
                        kind: ControlKind::Toggle,
                        options: &[],
                        min: None,
                        max: None,
                        step: None,
                        unit: "",
                    },
                    cards_ctrl(
                        "surface.card_style",
                        "Dashboard Card Surface",
                        "Card surface geometry for workspace dashboards & analytics panels.",
                        OPT_SURFACE_CARD,
                    ),
                    cards_ctrl(
                        "surface.card_border_style",
                        "Dashboard Card Border",
                        "Fine-tune card & panel borders independently.",
                        OPT_CARD_BORDER_STYLE,
                    ),
                    cards_ctrl(
                        "surface.card_bg_style",
                        "Dashboard Card Background",
                        "Override card surface fill independently.",
                        OPT_CARD_BG_STYLE,
                    ),
                    StudioControl {
                        path: "surface.radius_px",
                        label: "Dashboard Corner Radius",
                        description: "Corner rounding for workspace dashboard cards & panels.",
                        kind: ControlKind::Range,
                        options: &[],
                        min: Some(0.0),
                        max: Some(20.0),
                        step: Some(1.0),
                        unit: "px",
                    },
                    surface_chrome("components.chat_page.component_chrome.dashboard_layout"),
                ],
            },
            StudioSubComponent {
                id: "dashboard_charts",
                group: "Dashboard",
                label: "Analytics Charts",
                description: "Visual chart rendering aesthetic plus Token Trends and Tool/Model Spend charts.",
                preview: "dashboard_charts",
                controls: &[
                    StudioControl {
                        path: "components.dashboard.chart_theme",
                        label: "Chart Visual Style",
                        description: "Rendering aesthetic across latency, spend, trends, and storage breakdowns.",
                        kind: ControlKind::Cards,
                        options: OPT_DASHBOARD_CHART_THEME,
                        min: None,
                        max: None,
                        step: None,
                        unit: "",
                    },
                    StudioControl {
                        path: "components.dashboard.show_token_trends",
                        label: "Token & KV-Cache Trends Chart",
                        description: "Daily prompt, completion, and cached token volume chart.",
                        kind: ControlKind::Toggle,
                        options: &[],
                        min: None,
                        max: None,
                        step: None,
                        unit: "",
                    },
                    StudioControl {
                        path: "components.dashboard.show_tools_table",
                        label: "Tool Latency & Model Spend Charts",
                        description: "ECharts latency/reliability and stacked model spend & KV cache charts.",
                        kind: ControlKind::Toggle,
                        options: &[],
                        min: None,
                        max: None,
                        step: None,
                        unit: "",
                    },
                    surface_chrome("components.chat_page.component_chrome.dashboard_charts"),
                ],
            },
            StudioSubComponent {
                id: "dashboard_heatmap",
                group: "Dashboard",
                label: "Activity Heatmap",
                description: "GitHub-style usage calendar visibility, cell silhouette, and time window.",
                preview: "dashboard_heatmap",
                controls: &[
                    StudioControl {
                        path: "components.dashboard.show_heatmap",
                        label: "Show Activity Heatmap",
                        description: "GitHub-style daily Zenko usage calendar heatmap.",
                        kind: ControlKind::Toggle,
                        options: &[],
                        min: None,
                        max: None,
                        step: None,
                        unit: "",
                    },
                    StudioControl {
                        path: "components.dashboard.heatmap_shape",
                        label: "Activity Heatmap Cells",
                        description: "Cell silhouette in the contribution calendar.",
                        kind: ControlKind::Cards,
                        options: OPT_DASHBOARD_HEATMAP_SHAPE,
                        min: None,
                        max: None,
                        step: None,
                        unit: "",
                    },
                    StudioControl {
                        path: "components.dashboard.heatmap_range",
                        label: "Activity Heatmap Window",
                        description: "Time span displayed in the contribution calendar.",
                        kind: ControlKind::Cards,
                        options: OPT_DASHBOARD_HEATMAP_RANGE,
                        min: None,
                        max: None,
                        step: None,
                        unit: "",
                    },
                    surface_chrome("components.chat_page.component_chrome.dashboard_heatmap"),
                ],
            },
            StudioSubComponent {
                id: "dashboard_modules",
                group: "Dashboard",
                label: "Meters, Vault & FAQ",
                description: "Toggle Usage Meter, API Keys Manager, Quota Gauges, Storage Donut, and FAQ.",
                preview: "dashboard_modules",
                controls: &[
                    StudioControl {
                        path: "components.dashboard.show_usage_meter",
                        label: "Usage & Spend Arc Meter",
                        description: "Multi-segment meter tracking daily budget, KV cache, and memory headroom.",
                        kind: ControlKind::Toggle,
                        options: &[],
                        min: None,
                        max: None,
                        step: None,
                        unit: "",
                    },
                    StudioControl {
                        path: "components.dashboard.show_api_keys",
                        label: "Encrypted API Keys Manager",
                        description: "Encrypted provider, web search, and gateway API key vault overview.",
                        kind: ControlKind::Toggle,
                        options: &[],
                        min: None,
                        max: None,
                        step: None,
                        unit: "",
                    },
                    StudioControl {
                        path: "components.dashboard.show_quota_gauges",
                        label: "Quota Gauge & Usage Ring",
                        description: "Animated radial QuotaGauge & multi-metric UsageRing dials.",
                        kind: ControlKind::Toggle,
                        options: &[],
                        min: None,
                        max: None,
                        step: None,
                        unit: "",
                    },
                    StudioControl {
                        path: "components.dashboard.show_storage_vault",
                        label: "Storage & Vault Donut",
                        description: "Disk breakdown chart and encrypted ChaCha20-Poly1305 vault summary.",
                        kind: ControlKind::Toggle,
                        options: &[],
                        min: None,
                        max: None,
                        step: None,
                        unit: "",
                    },
                    StudioControl {
                        path: "components.dashboard.show_faq",
                        label: "Interactive FAQ",
                        description: "Conversational Q&A guide to Zenko shortcuts, vault, and daemon architecture.",
                        kind: ControlKind::Toggle,
                        options: &[],
                        min: None,
                        max: None,
                        step: None,
                        unit: "",
                    },
                    surface_chrome("components.chat_page.component_chrome.dashboard_modules"),
                ],
            },
            StudioSubComponent {
                id: "knowledge_graph",
                group: "Knowledge Graph",
                label: "Graph Style, Layout & HUD",
                description: "Visual graph style (Cosmic Universe, Graph Flowchart, Obsidian Minimal, Neural Circuit), hover-only connected labels, physics layout, node sizing, and HUD chrome.",
                preview: "knowledge_graph",
                controls: &[
                    StudioControl {
                        path: "components.knowledge_graph.graph_style",
                        label: "Graph Visual Style",
                        description: "Choose Cosmic Universe, Graph Flowchart, Obsidian Minimal, or Neural Circuit rendering.",
                        kind: ControlKind::Cards,
                        options: OPT_GRAPH_STYLE,
                        min: None,
                        max: None,
                        step: None,
                        unit: "",
                    },
                    StudioControl {
                        path: "components.knowledge_graph.label_mode",
                        label: "Node Name Visibility",
                        description: "Show names only on hovered node + animated connected neighbors (default), top hubs + hover, all labels, or hidden.",
                        kind: ControlKind::Cards,
                        options: OPT_GRAPH_LABEL_MODE,
                        min: None,
                        max: None,
                        step: None,
                        unit: "",
                    },
                    StudioControl {
                        path: "components.knowledge_graph.default_layout",
                        label: "Default Graph Layout",
                        description: "Initial physics arrangement when opening the Knowledge Graph workbench.",
                        kind: ControlKind::Cards,
                        options: OPT_GRAPH_LAYOUT,
                        min: None,
                        max: None,
                        step: None,
                        unit: "",
                    },
                    StudioControl {
                        path: "components.knowledge_graph.size_metric",
                        label: "Node Sizing Metric",
                        description: "Scale nodes by God-Node centrality, connection degree, or uniform radius.",
                        kind: ControlKind::Cards,
                        options: OPT_GRAPH_SIZE_METRIC,
                        min: None,
                        max: None,
                        step: None,
                        unit: "",
                    },
                    StudioControl {
                        path: "components.knowledge_graph.hud_style",
                        label: "Graph HUD Panels",
                        description: "Floating translucent cards, minimal top strip, or docked hairline panels.",
                        kind: ControlKind::Cards,
                        options: OPT_GRAPH_HUD_STYLE,
                        min: None,
                        max: None,
                        step: None,
                        unit: "",
                    },
                    StudioControl {
                        path: "components.knowledge_graph.show_community_hulls",
                        label: "Show Community Hulls",
                        description: "Draw dashed modularity boundaries around detected concept communities.",
                        kind: ControlKind::Toggle,
                        options: &[],
                        min: None,
                        max: None,
                        step: None,
                        unit: "",
                    },
                    StudioControl {
                        path: "components.knowledge_graph.show_arrows",
                        label: "Show Directional Edge Arrows",
                        description: "Render directional arrowheads along extracted & inferred graph links.",
                        kind: ControlKind::Toggle,
                        options: &[],
                        min: None,
                        max: None,
                        step: None,
                        unit: "",
                    },
                    StudioControl {
                        path: "components.knowledge_graph.show_labels",
                        label: "Show Node Labels",
                        description: "Render titles beside nodes based on zoom depth and centrality.",
                        kind: ControlKind::Toggle,
                        options: &[],
                        min: None,
                        max: None,
                        step: None,
                        unit: "",
                    },
                    StudioControl {
                        path: "components.knowledge_graph.show_glow",
                        label: "Luminous Node Corona Glow",
                        description: "Soft theme-harmonized corona glow and stellar cores on God Nodes, hubs, and focused neighbors.",
                        kind: ControlKind::Toggle,
                        options: &[],
                        min: None,
                        max: None,
                        step: None,
                        unit: "",
                    },
                    StudioControl {
                        path: "components.knowledge_graph.show_particles",
                        label: "Relation Pulse Particles",
                        description: "Animate luminous energy pulses gliding along active and connected graph edges.",
                        kind: ControlKind::Toggle,
                        options: &[],
                        min: None,
                        max: None,
                        step: None,
                        unit: "",
                    },
                    StudioControl {
                        path: "components.knowledge_graph.curved_links",
                        label: "Curved Connections",
                        description: "Use smooth quadratic Bezier curves instead of crisp straight lines between connected nodes.",
                        kind: ControlKind::Toggle,
                        options: &[],
                        min: None,
                        max: None,
                        step: None,
                        unit: "",
                    },
                    StudioControl {
                        path: "components.knowledge_graph.show_space_field",
                        label: "Ambient Depth Starfield",
                        description: "Render a subtle parallax micro-starfield across the dark cosmic canvas.",
                        kind: ControlKind::Toggle,
                        options: &[],
                        min: None,
                        max: None,
                        step: None,
                        unit: "",
                    },
                    surface_chrome("components.chat_page.component_chrome.knowledge_graph"),
                ],
            },
            StudioSubComponent {
                id: "cron_cards",
                group: "Automation & Agents",
                label: "Cron & Run Schedules",
                description: "Scheduled Task cards, Run Schedule cadence boards, or Compact Cron List in Automation.",
                preview: "cron_cards",
                controls: &[StudioControl {
                    path: "components.workspace_views.cron_card_style",
                    label: "Cron Job & Schedule UI",
                    description: "Visual style for scheduled cron jobs, cadence slots, and Run Now triggers.",
                    kind: ControlKind::Cards,
                    options: OPT_CRON_CARD_STYLE,
                    min: None,
                    max: None,
                    step: None,
                    unit: "",
                },
                    surface_chrome("components.chat_page.component_chrome.cron_cards"),
                ],
            },
            StudioSubComponent {
                id: "agent_builder",
                group: "Automation & Agents",
                label: "Agent & Loop Builder",
                description: "Visual modular workflow builder for autonomous Goal Loops and verification checks.",
                preview: "agent_builder",
                controls: &[StudioControl {
                    path: "components.workspace_views.agent_builder_style",
                    label: "Agent Builder Style",
                    description: "Choose Visual Agent Builder or Compact Form inside Automation.",
                    kind: ControlKind::Cards,
                    options: OPT_AGENT_BUILDER_STYLE,
                    min: None,
                    max: None,
                    step: None,
                    unit: "",
                },
                    surface_chrome("components.chat_page.component_chrome.agent_builder"),
                ],
            },
            StudioSubComponent {
                id: "agent_roster",
                group: "Automation & Agents",
                label: "Agent Roster",
                description: "Live subagent & orchestrator roster cards rendered in Dashboard and Activity Monitor.",
                preview: "agent_roster",
                controls: &[StudioControl {
                    path: "components.workspace_views.agent_roster_style",
                    label: "Agent Roster Presentation",
                    description: "Structured roster cards, subagent handoff view, compact cards, or minimal rows.",
                    kind: ControlKind::Cards,
                    options: OPT_AGENT_ROSTER_STYLE,
                    min: None,
                    max: None,
                    step: None,
                    unit: "",
                },
                    surface_chrome("components.chat_page.component_chrome.agent_roster"),
                ],
            },
            StudioSubComponent {
                id: "model_fallback",
                group: "Settings Cards",
                label: "Model Fallback Chain",
                description: "Interactive ordered primary -> fallback model chain inside Settings.",
                preview: "model_fallback",
                controls: &[StudioControl {
                    path: "components.workspace_views.model_fallback_style",
                    label: "Model Fallback Editor",
                    description: "Visual Fallback Chain (reorder, primary badge, quick add) or Classic Comma Input.",
                    kind: ControlKind::Cards,
                    options: OPT_MODEL_FALLBACK_STYLE,
                    min: None,
                    max: None,
                    step: None,
                    unit: "",
                },
                    surface_chrome("components.chat_page.component_chrome.model_fallback"),
                ],
            },
            StudioSubComponent {
                id: "mcp_servers",
                group: "Settings Cards",
                label: "MCP Server Cards",
                description: "Connector cards for configured stdio & HTTP MCP servers inside Settings.",
                preview: "mcp_servers",
                controls: &[StudioControl {
                    path: "components.workspace_views.mcp_servers_style",
                    label: "MCP Servers View Style",
                    description: "Choose MCP Server Cards or Compact Rows.",
                    kind: ControlKind::Cards,
                    options: OPT_MCP_SERVERS_STYLE,
                    min: None,
                    max: None,
                    step: None,
                    unit: "",
                },
                    surface_chrome("components.chat_page.component_chrome.mcp_servers"),
                ],
            },
        ],
    },

    // ─── 6. ZENKO BROWSER ──────────────────────────────────────────────────────
    StudioCategory {
        id: "zenko_browser",
        label: "ZBrowser",
        description: "Customize Zenko's native browser top bar, window controls, Border Beam & Aura animation, AI Cursor, and Floating Control Menu.",
        preview: "browser_chrome",
        sub_components: &[
            StudioSubComponent {
                id: "browser_chrome",
                group: "Window & Overlays",
                label: "Window & Top Bar",
                description: "Theme-matched GTK3 top bar density and minimize/maximize/close window control silhouette.",
                preview: "browser_chrome",
                controls: &[
                    StudioControl {
                        path: "components.browser.chrome_style",
                        label: "Top Bar Style",
                        description: "Strictly inherits your active 60/30/10 background, surface, border, and accent colors.",
                        kind: ControlKind::Cards,
                        options: OPT_BROWSER_CHROME_STYLE,
                        min: None,
                        max: None,
                        step: None,
                        unit: "",
                    },
                    StudioControl {
                        path: "components.browser.window_controls",
                        label: "Window Controls",
                        description: "Minimize, maximize/restore, and close button style in ZBrowser's top bar.",
                        kind: ControlKind::Cards,
                        options: OPT_BROWSER_WINDOW_CONTROLS,
                        min: None,
                        max: None,
                        step: None,
                        unit: "",
                    },
                    surface_chrome("components.chat_page.component_chrome.browser_chrome"),
                ],
            },
            StudioSubComponent {
                id: "browser_beam",
                group: "Window & Overlays",
                label: "Border Beam & Aura",
                description: "GPU-composited Border Beam & ambient viewport Aura strictly inheriting your global theme accent.",
                preview: "browser_beam",
                controls: &[
                    StudioControl {
                        path: "components.browser.beam_enabled",
                        label: "Enable Border Beam / Aura",
                        description: "Show animated glow around the live browser viewport during agent activity (auto-hidden during screenshots).",
                        kind: ControlKind::Toggle,
                        options: &[],
                        min: None,
                        max: None,
                        step: None,
                        unit: "",
                    },
                    StudioControl {
                        path: "components.browser.beam_style",
                        label: "Beam & Aura Style",
                        description: "Border Beam, soft living Ambient Aura, Orbital Dual, or Precision Corners.",
                        kind: ControlKind::Cards,
                        options: OPT_BROWSER_BEAM_STYLE,
                        min: None,
                        max: None,
                        step: None,
                        unit: "",
                    },
                    StudioControl {
                        path: "components.browser.beam_strength",
                        label: "Glow Intensity",
                        description: "Control brightness and bloom intensity of the border beam and ambient aura.",
                        kind: ControlKind::Range,
                        options: &[],
                        min: Some(0.1),
                        max: Some(1.0),
                        step: Some(0.05),
                        unit: "",
                    },
                    surface_chrome("components.chat_page.component_chrome.browser_beam"),
                ],
            },
            StudioSubComponent {
                id: "browser_cursor",
                group: "Window & Overlays",
                label: "AI Cursor & HUD",
                description: "Customize the live Bibata AI pointer, click ripple, Floating Control Menu, and Page-Agent HUD.",
                preview: "browser_cursor",
                controls: &[
                    StudioControl {
                        path: "components.browser.cursor_enabled",
                        label: "Enable Bibata AI Cursor",
                        description: "Render a smooth gliding Bibata cursor with click ripple whenever Zenko interacts with elements.",
                        kind: ControlKind::Toggle,
                        options: &[],
                        min: None,
                        max: None,
                        step: None,
                        unit: "",
                    },
                    StudioControl {
                        path: "components.browser.cursor_style",
                        label: "Bibata Cursor Preset",
                        description: "Authentic Bibata Modern (rounded) and Original (sharp) silhouettes.",
                        kind: ControlKind::Cards,
                        options: OPT_BROWSER_CURSOR_STYLE,
                        min: None,
                        max: None,
                        step: None,
                        unit: "",
                    },
                    StudioControl {
                        path: "components.browser.cursor_size_px",
                        label: "Cursor Size",
                        description: "Rendered pointer size in logical viewport pixels.",
                        kind: ControlKind::Range,
                        options: &[],
                        min: Some(18.0),
                        max: Some(48.0),
                        step: Some(2.0),
                        unit: "px",
                    },
                    StudioControl {
                        path: "components.browser.floating_menu_enabled",
                        label: "Floating Control Menu",
                        description: "Show the live Pause / Page Agent / Hide pill inside the browser viewport.",
                        kind: ControlKind::Toggle,
                        options: &[],
                        min: None,
                        max: None,
                        step: None,
                        unit: "",
                    },
                    StudioControl {
                        path: "components.browser.floating_menu_position",
                        label: "Floating Menu Position",
                        description: "Choose where the floating control pill docks inside the browser viewport.",
                        kind: ControlKind::Cards,
                        options: OPT_BROWSER_MENU_POS,
                        min: None,
                        max: None,
                        step: None,
                        unit: "",
                    },
                    StudioControl {
                        path: "components.browser.page_agent_hud",
                        label: "Page-Agent HUD & Action Tags",
                        description: "Display compact action labels beside the cursor and @e target badges.",
                        kind: ControlKind::Toggle,
                        options: &[],
                        min: None,
                        max: None,
                        step: None,
                        unit: "",
                    },
                    surface_chrome("components.chat_page.component_chrome.browser_cursor"),
                ],
            },
        ],
    },
];

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn studio_schema_enforces_global_theme_colors_and_fonts_only() {
        let mut seen_sub_ids = HashSet::new();
        for cat in STUDIO_SCHEMA {
            for sub in cat.sub_components {
                assert!(
                    seen_sub_ids.insert(sub.id),
                    "duplicate studio sub_component id `{}`",
                    sub.id
                );
                assert!(!sub.controls.is_empty(), "sub_component `{}` has no controls", sub.id);
                for ctrl in sub.controls {
                    assert!(
                        !matches!(ctrl.kind, ControlKind::Color),
                        "per-component color picker `{}` is forbidden; components must inherit global theme colors",
                        ctrl.path
                    );
                    if ctrl.path.starts_with("typography.") {
                        assert_eq!(
                            cat.id, "foundation",
                            "font control `{}` must live only in `foundation` (found in `{}`)",
                            ctrl.path, cat.id
                        );
                    }
                    assert!(
                        !ctrl.path.contains("beam_color_variant"),
                        "per-component beam color `{}` is forbidden; beams inherit global theme accent",
                        ctrl.path
                    );
                }
            }
        }
    }

    #[test]
    fn chat_ui_style_presets_reference_valid_chatcn_modes() {
        let valid_modes: HashSet<&str> = OPT_CHATCN_MODE.iter().map(|o| o.value).collect();
        assert!(valid_modes.contains("interleaved"));
        assert!(valid_modes.contains("calm_status"));
        assert!(valid_modes.contains("vertical_stream"));
        assert_eq!(CHAT_UI_STYLE_PRESETS.len(), 3);
        for preset in CHAT_UI_STYLE_PRESETS {
            assert!(
                valid_modes.contains(preset.execution_flow_mode),
                "preset `{}` references unknown chatcn_mode `{}`",
                preset.id,
                preset.execution_flow_mode
            );
            assert!(!preset.entries.is_empty(), "preset `{}` must have entries", preset.id);
        }
    }

    #[test]
    fn every_component_has_independent_surface_chrome_and_no_global_component_chrome() {
        for cat in STUDIO_SCHEMA {
            for sub in cat.sub_components {
                for ctrl in sub.controls {
                    assert!(
                        ctrl.path != "components.chat_page.chatcn_border_style"
                            && ctrl.path != "components.chat_page.chatcn_corner_style"
                            && ctrl.path != "components.chat_page.chatcn_surface_bg",
                        "global component chrome `{}` must not exist; every component owns its own surface_chrome",
                        ctrl.path
                    );
                }
                let is_inner_drawer_panel =
                    sub.group == "Prompt Input Shell Drawer" && sub.id != "composer_action_drawer";
                if is_inner_drawer_panel {
                    assert!(
                        !sub.controls.iter().any(|c| matches!(c.kind, ControlKind::SurfaceChrome)),
                        "frameless inner drawer panel `{}` must not expose outer Border/Radius/Background surface_chrome",
                        sub.id
                    );
                    assert!(
                        sub.controls
                            .iter()
                            .any(|c| c.path == "components.chat_page.composer_drawer_button_shape"),
                        "inner drawer panel `{}` must expose drawer button customization",
                        sub.id
                    );
                } else if sub.id != "chatcn_canvas_layout" && sub.id != "chatcn_background_skins" {
                    assert!(
                        sub.controls.iter().any(|c| matches!(c.kind, ControlKind::SurfaceChrome)),
                        "component `{}` must expose independent Border/Radius/Background surface_chrome",
                        sub.id
                    );
                }
                if cat.id == "chat_page" {
                    assert!(
                        sub.controls.iter().any(|c| !matches!(c.kind, ControlKind::SurfaceChrome)),
                        "chat_page component `{}` must expose at least one style or behavior option in addition to surface_chrome",
                        sub.id
                    );
                }
            }
        }
    }

    #[test]
    fn composer_focus_includes_all_rim_loader_styles_and_prompt_shell_exposes_shadow_density() {
        let focus_values: HashSet<&str> = OPT_COMPOSER_FOCUS_STYLE.iter().map(|o| o.value).collect();
        for rim_opt in OPT_COMPOSER_LOADER_STYLE {
            assert!(
                focus_values.contains(rim_opt.value),
                "OPT_COMPOSER_FOCUS_STYLE is missing Active Rim Loader option `{}`",
                rim_opt.value
            );
        }

        let chat_cat = STUDIO_SCHEMA
            .iter()
            .find(|c| c.id == "chat_page")
            .expect("chat_page studio category");
        let prompt_sub = chat_cat
            .sub_components
            .iter()
            .find(|s| s.id == "chatcn_prompt_input")
            .expect("chatcn_prompt_input sub-component");
        assert!(
            prompt_sub
                .controls
                .iter()
                .any(|c| c.path == "components.chat_page.composer_backdrop_shadow_density"),
            "chatcn_prompt_input must expose composer_backdrop_shadow_density"
        );
        let attach_menu_sub = chat_cat
            .sub_components
            .iter()
            .find(|s| s.id == "prompt_attach_menu")
            .expect("prompt_attach_menu sub-component");
        assert!(
            attach_menu_sub
                .controls
                .iter()
                .any(|c| c.path == "components.chat_page.prompt_attach_menu_style"),
            "prompt_attach_menu must expose prompt_attach_menu_style"
        );
        assert!(
            OPT_PROMPT_ATTACH_MENU_STYLE
                .iter()
                .any(|o| o.value == "minimal_icons"),
            "OPT_PROMPT_ATTACH_MENU_STYLE must include minimal_icons"
        );
        assert_eq!(
            OPT_THINKING_ORB_STATE.first().map(|o| o.value),
            Some("auto"),
            "OPT_THINKING_ORB_STATE must expose `auto` first"
        );
    }

    #[test]
    fn prompt_card_and_agent_activity_artifact_controls_are_wired() {
        let defaults = crate::ui::UiCustomization::default();
        assert_eq!(defaults.components.chat_page.chatcn_plan_placement, "agent_activity");
        assert_eq!(defaults.components.chat_page.chatcn_brainstorm_placement, "agent_activity");
        assert_eq!(defaults.components.chat_page.chatcn_changed_files_placement, "agent_activity");
        assert_eq!(defaults.components.chat_page.chatcn_clarification_trace_style, "qa_compact");
        assert!(defaults.components.chat_page.chatcn_enable_prompt_cards);
        assert_eq!(defaults.components.chat_page.chatcn_prompt_card_variant, "chatgpt_canvas");
        assert_eq!(defaults.components.chat_page.chatcn_zcraft_card_variant, "soft_pill");
        assert_eq!(defaults.components.chat_page.chatcn_zcraft_icon_style, "monochrome");
        assert!(defaults.components.chat_page.chatcn_media_gen_enabled);
        assert!(defaults.components.chat_page.chatcn_image_gen_enabled);
        assert_eq!(defaults.components.chat_page.chatcn_image_gen_variant, "beui_dither");
        assert_eq!(defaults.components.chat_page.chatcn_image_gen_size, "balanced");
        assert_eq!(defaults.components.chat_page.chatcn_image_gen_badge_visibility, "hover_only");
        assert!(defaults.components.chat_page.chatcn_image_gen_interactive);
        assert!(defaults.components.chat_page.chatcn_image_gen_show_prompt);
        assert!(defaults.components.chat_page.chatcn_video_gen_enabled);
        assert_eq!(defaults.components.chat_page.chatcn_video_gen_variant, "beui_cinema_dither");
        assert_eq!(defaults.components.chat_page.chatcn_video_player_style, "minimal_bar");
        assert_eq!(defaults.components.chat_page.chatcn_video_gen_size, "balanced");
        assert_eq!(defaults.components.chat_page.chatcn_video_gen_badge_visibility, "hover_only");
        assert!(defaults.components.chat_page.chatcn_video_gen_interactive);
        assert!(defaults.components.chat_page.chatcn_video_gen_show_prompt);
        assert_eq!(defaults.components.chat_page.chatcn_media_gen_size, "balanced");
        assert!(defaults.components.chat_page.chatcn_media_gen_interactive);
        assert!(defaults.components.chat_page.chatcn_media_gen_show_prompt);
        assert_eq!(defaults.components.preview_sidebar.shell_style, "attached_split");
        assert_eq!(defaults.components.preview_sidebar.tab_style, "pill_tabs");
        assert_eq!(defaults.components.preview_sidebar.width_preset, "balanced");
        assert!(defaults.components.preview_sidebar.auto_hide_dock);
        assert!(defaults.components.preview_sidebar.show_open_new_tab_button);

        let preview_cat = STUDIO_SCHEMA
            .iter()
            .find(|c| c.id == "preview_sidebar")
            .expect("preview_sidebar studio category");
        assert!(
            preview_cat
                .sub_components
                .iter()
                .any(|s| s.id == "preview_sidebar_shell")
        );
        assert_eq!(defaults.layout.app_zoom_percent, 100);
        assert_eq!(defaults.layout.chat_zoom_percent, 100);
        assert_eq!(defaults.components.desktop_titlebar.layout_mode, "pinned");
        assert_eq!(defaults.components.desktop_titlebar.style, "minimal");
        assert_eq!(defaults.components.desktop_titlebar.controls_style, "minimal_icons");
        assert_eq!(defaults.components.desktop_titlebar.controls_side, "right");
        assert_eq!(defaults.components.desktop_titlebar.height_px, 34);
        assert_eq!(defaults.components.desktop_titlebar.zoom_style, "bordered_pill");
        assert!(defaults.components.desktop_titlebar.show_logo);
        assert!(defaults.components.desktop_titlebar.show_title);
        assert!(
            STUDIO_SCHEMA
                .iter()
                .any(|c| c.id == "desktop_titlebar")
        );

        let chat_cat = STUDIO_SCHEMA
            .iter()
            .find(|c| c.id == "chat_page")
            .expect("chat_page studio category");
        let zcraft_card = chat_cat
            .sub_components
            .iter()
            .find(|s| s.id == "chatcn_zcraft_card")
            .expect("chatcn_zcraft_card sub-component");
        assert!(
            zcraft_card
                .controls
                .iter()
                .any(|c| c.path == "components.chat_page.chatcn_zcraft_card_variant")
        );
        assert!(
            zcraft_card
                .controls
                .iter()
                .any(|c| c.path == "components.chat_page.chatcn_zcraft_icon_style")
        );
        let image_gen = chat_cat
            .sub_components
            .iter()
            .find(|s| s.id == "chatcn_image_generation")
            .expect("chatcn_image_generation sub-component");
        assert!(
            image_gen
                .controls
                .iter()
                .any(|c| c.path == "components.chat_page.chatcn_image_gen_variant")
        );
        assert!(
            image_gen
                .controls
                .iter()
                .any(|c| c.path == "components.chat_page.chatcn_image_gen_badge_visibility")
        );
        let video_gen = chat_cat
            .sub_components
            .iter()
            .find(|s| s.id == "chatcn_video_generation")
            .expect("chatcn_video_generation sub-component");
        assert!(
            video_gen
                .controls
                .iter()
                .any(|c| c.path == "components.chat_page.chatcn_video_gen_variant")
        );
        assert!(
            video_gen
                .controls
                .iter()
                .any(|c| c.path == "components.chat_page.chatcn_video_player_style")
        );
        assert!(
            video_gen
                .controls
                .iter()
                .any(|c| c.path == "components.chat_page.chatcn_video_gen_badge_visibility")
        );
        let prompt_card = chat_cat
            .sub_components
            .iter()
            .find(|s| s.id == "chatcn_prompt_card")
            .expect("chatcn_prompt_card sub-component");
        assert!(
            prompt_card
                .controls
                .iter()
                .any(|c| c.path == "components.chat_page.chatcn_prompt_card_variant")
        );
        let qa_trace = chat_cat
            .sub_components
            .iter()
            .find(|s| s.id == "chatcn_clarification_trace")
            .expect("chatcn_clarification_trace sub-component");
        assert!(
            qa_trace
                .controls
                .iter()
                .any(|c| c.path == "components.chat_page.chatcn_clarification_trace_style")
        );
        let plan = chat_cat
            .sub_components
            .iter()
            .find(|s| s.id == "chatcn_plan")
            .expect("chatcn_plan sub-component");
        assert!(
            plan.controls
                .iter()
                .any(|c| c.path == "components.chat_page.chatcn_plan_placement")
        );
    }
}
