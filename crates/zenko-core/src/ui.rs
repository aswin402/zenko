use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ThemeMode {
    #[default]
    Dark,
    Light,
    System,
}

impl ThemeMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Dark => "dark",
            Self::Light => "light",
            Self::System => "system",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ColorTokens {
    pub background: String,
    pub surface: String,
    pub card: String,
    pub border: String,
    pub foreground: String,
    pub muted: String,
    pub primary: String,
    pub primary_foreground: String,
    pub accent: String,
    pub destructive: String,
    pub success: String,
    pub warning: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ButtonStyle {
    Solid,
    Soft,
    Outline,
    #[default]
    Ghost,
    Glass,
    Glow,
    Tactile3d,
    Shimmer,
    VengeanceLiquid,
    VengeanceAnimated,
}

impl ButtonStyle {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Solid => "solid",
            Self::Soft => "soft",
            Self::Outline => "outline",
            Self::Ghost => "ghost",
            Self::Glass => "glass",
            Self::Glow => "glow",
            Self::Tactile3d => "tactile3d",
            Self::Shimmer => "shimmer",
            Self::VengeanceLiquid => "vengeance_liquid",
            Self::VengeanceAnimated => "vengeance_animated",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ButtonShape {
    Sharp,
    Rounded,
    #[default]
    Soft,
    Pill,
}

impl ButtonShape {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Sharp => "sharp",
            Self::Rounded => "rounded",
            Self::Soft => "soft",
            Self::Pill => "pill",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ComponentSize {
    Compact,
    #[default]
    Default,
    Comfortable,
}

impl ComponentSize {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Compact => "compact",
            Self::Default => "default",
            Self::Comfortable => "comfortable",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ButtonMotion {
    None,
    SubtleLift,
    #[default]
    ScalePress,
    MagneticGlow,
}

impl ButtonMotion {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::SubtleLift => "subtle_lift",
            Self::ScalePress => "scale_press",
            Self::MagneticGlow => "magnetic_glow",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ButtonCustomization {
    #[serde(default)]
    pub style: ButtonStyle,
    #[serde(default)]
    pub shape: ButtonShape,
    #[serde(default)]
    pub size: ComponentSize,
    #[serde(default)]
    pub motion: ButtonMotion,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum IconPack {
    Lucide,
    Pulsoicon,
    Iconsax,
    Hugeicons,
    #[default]
    Itshover,
    Tabler,
    Aicanvas,
    Humbleicons,
    Majesticons,
    Dooicons,
    Phosphor,
    Heroicons,
    Pixel,
}

impl IconPack {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Lucide => "lucide",
            Self::Pulsoicon => "pulsoicon",
            Self::Iconsax => "iconsax",
            Self::Hugeicons => "hugeicons",
            Self::Itshover => "itshover",
            Self::Tabler => "tabler",
            Self::Aicanvas => "aicanvas",
            Self::Humbleicons => "humbleicons",
            Self::Majesticons => "majesticons",
            Self::Dooicons => "dooicons",
            Self::Phosphor => "phosphor",
            Self::Heroicons => "heroicons",
            Self::Pixel => "pixel",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum IconStyle {
    #[default]
    Outline,
    Duotone,
    Solid,
}

impl IconStyle {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Outline => "outline",
            Self::Duotone => "duotone",
            Self::Solid => "solid",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IconCustomization {
    #[serde(default)]
    pub pack: IconPack,
    #[serde(default = "default_icon_stroke")]
    pub stroke_width: f32,
    #[serde(default)]
    pub style: IconStyle,
    #[serde(default = "default_icon_size")]
    pub size_px: u16,
    #[serde(default)]
    pub overrides: BTreeMap<String, String>,
}

impl Default for IconCustomization {
    fn default() -> Self {
        Self {
            pack: IconPack::Itshover,
            stroke_width: default_icon_stroke(),
            style: IconStyle::Outline,
            size_px: default_icon_size(),
            overrides: BTreeMap::new(),
        }
    }
}

fn default_icon_stroke() -> f32 {
    1.75
}
fn default_icon_size() -> u16 {
    16
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SurfaceStyle {
    MinimalTop,
    MinimalBottom,
    Borderless,
    #[default]
    GhostHairline,
    Flat,
    Bordered,
    Elevated,
    Glass,
    Spotlight,
}

impl SurfaceStyle {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::MinimalTop => "minimal_top",
            Self::MinimalBottom => "minimal_bottom",
            Self::Borderless => "borderless",
            Self::GhostHairline => "ghost_hairline",
            Self::Flat => "flat",
            Self::Bordered => "bordered",
            Self::Elevated => "elevated",
            Self::Glass => "glass",
            Self::Spotlight => "spotlight",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum BgPattern {
    #[default]
    Clean,
    DotGrid,
    TechGrid,
    AmbientGlow,
}

impl BgPattern {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Clean => "clean",
            Self::DotGrid => "dot_grid",
            Self::TechGrid => "tech_grid",
            Self::AmbientGlow => "ambient_glow",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SurfaceCustomization {
    #[serde(default)]
    pub card_style: SurfaceStyle,
    #[serde(default)]
    pub bg_pattern: BgPattern,
    #[serde(default = "default_radius_px")]
    pub radius_px: u16,
    #[serde(default = "default_border_contrast")]
    pub border_contrast: String,
    #[serde(default = "default_card_border_style")]
    pub card_border_style: String,
    #[serde(default = "default_card_bg_style")]
    pub card_bg_style: String,
    #[serde(default = "default_scrollbar_style")]
    pub scrollbar_style: String,
    #[serde(default = "default_scrollbar_width_px")]
    pub scrollbar_width_px: u8,
    #[serde(default = "default_scrollbar_thumb_height_px")]
    pub scrollbar_thumb_height_px: u8,
    #[serde(default = "default_scrollbar_horizontal_thumb_width_px")]
    pub scrollbar_horizontal_thumb_width_px: u8,
    #[serde(default = "default_scrollbar_color")]
    pub scrollbar_color: String,
    #[serde(default)]
    pub scrollbar_custom_color: String,
    #[serde(default = "default_scroll_indicator")]
    pub scroll_indicator: String,
    #[serde(default = "default_input_caret_style")]
    pub input_caret_style: String,
    #[serde(default = "default_tabs_variant")]
    pub tabs_variant: String,
    #[serde(default = "default_accordion_style")]
    pub accordion_style: String,
    #[serde(default = "default_alert_style")]
    pub alert_style: String,
    #[serde(default = "default_command_palette_style")]
    pub command_palette_style: String,
    #[serde(default = "default_toast_style")]
    pub toast_style: String,
    #[serde(default = "default_toast_position")]
    pub toast_position: String,
    #[serde(default = "default_link_hover_style")]
    pub link_hover_style: String,
    #[serde(default = "default_modal_style")]
    pub modal_style: String,
    #[serde(default = "default_popover_style")]
    pub popover_style: String,
    #[serde(default = "default_menu_open_animation")]
    pub menu_open_animation: String,
    #[serde(default = "default_element_chrome")]
    pub element_chrome: String,
    #[serde(default = "default_table_style")]
    pub table_style: String,
    #[serde(default = "default_tooltip_style")]
    pub tooltip_style: String,
    #[serde(default = "default_tooltip_shape")]
    pub tooltip_shape: String,
    #[serde(default = "default_tooltip_motion")]
    pub tooltip_motion: String,
    #[serde(default = "default_true_ui")]
    pub show_hover_hints: bool,
    #[serde(default = "default_badge_style")]
    pub badge_style: String,
    #[serde(default = "default_checkbox_style")]
    pub checkbox_style: String,
}

impl Default for SurfaceCustomization {
    fn default() -> Self {
        Self {
            card_style: SurfaceStyle::GhostHairline,
            bg_pattern: BgPattern::Clean,
            radius_px: default_radius_px(),
            border_contrast: default_border_contrast(),
            card_border_style: default_card_border_style(),
            card_bg_style: default_card_bg_style(),
            scrollbar_style: default_scrollbar_style(),
            scrollbar_width_px: default_scrollbar_width_px(),
            scrollbar_thumb_height_px: default_scrollbar_thumb_height_px(),
            scrollbar_horizontal_thumb_width_px: default_scrollbar_horizontal_thumb_width_px(),
            scrollbar_color: default_scrollbar_color(),
            scrollbar_custom_color: String::new(),
            scroll_indicator: default_scroll_indicator(),
            input_caret_style: default_input_caret_style(),
            tabs_variant: default_tabs_variant(),
            accordion_style: default_accordion_style(),
            alert_style: default_alert_style(),
            command_palette_style: default_command_palette_style(),
            toast_style: default_toast_style(),
            toast_position: default_toast_position(),
            link_hover_style: default_link_hover_style(),
            modal_style: default_modal_style(),
            popover_style: default_popover_style(),
            menu_open_animation: default_menu_open_animation(),
            element_chrome: default_element_chrome(),
            table_style: default_table_style(),
            tooltip_style: default_tooltip_style(),
            tooltip_shape: default_tooltip_shape(),
            tooltip_motion: default_tooltip_motion(),
            show_hover_hints: true,
            badge_style: default_badge_style(),
            checkbox_style: default_checkbox_style(),
        }
    }
}

fn default_radius_px() -> u16 {
    9
}
fn default_border_contrast() -> String {
    "normal".to_string()
}
fn default_card_border_style() -> String {
    "inherit".to_string()
}
fn default_card_bg_style() -> String {
    "inherit".to_string()
}
fn default_scrollbar_style() -> String {
    "minimal".to_string()
}
fn default_scrollbar_width_px() -> u8 {
    2
}
fn default_scrollbar_thumb_height_px() -> u8 {
    20
}
fn default_scrollbar_horizontal_thumb_width_px() -> u8 {
    36
}
fn default_menu_open_animation() -> String {
    "blur_rise".to_string()
}
fn default_scrollbar_color() -> String {
    "theme_accent".to_string()
}
fn default_scroll_indicator() -> String {
    "skiper87_fade".to_string()
}
fn default_input_caret_style() -> String {
    "glow_beam".to_string()
}
fn default_tabs_variant() -> String {
    "underline".to_string()
}
fn default_accordion_style() -> String {
    "bouncy".to_string()
}
fn default_alert_style() -> String {
    "beui_alert".to_string()
}
fn default_command_palette_style() -> String {
    "default".to_string()
}
fn default_toast_style() -> String {
    "beui_toast_stack".to_string()
}
fn default_toast_position() -> String {
    "bottom_right".to_string()
}
fn default_link_hover_style() -> String {
    "zenko_underline".to_string()
}
fn default_modal_style() -> String {
    "scale".to_string()
}
fn default_popover_style() -> String {
    "gooey".to_string()
}
fn default_element_chrome() -> String {
    "borderless".to_string()
}
fn default_table_style() -> String {
    "striped".to_string()
}
fn default_badge_style() -> String {
    "beui_animated_badge".to_string()
}
fn default_checkbox_style() -> String {
    "beui_checkbox".to_string()
}
fn default_tooltip_style() -> String {
    "minimal_glass".to_string()
}
fn default_tooltip_shape() -> String {
    "pill".to_string()
}
fn default_tooltip_motion() -> String {
    "spring".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TypographyConfig {
    #[serde(default = "default_ui_font")]
    pub ui_font: String,
    #[serde(default = "default_mono_font")]
    pub mono_font: String,
    #[serde(default = "default_base_size")]
    pub base_size_px: u16,
    #[serde(default)]
    pub custom_ui_font: String,
    #[serde(default)]
    pub custom_mono_font: String,
}

impl Default for TypographyConfig {
    fn default() -> Self {
        Self {
            ui_font: default_ui_font(),
            mono_font: default_mono_font(),
            base_size_px: default_base_size(),
            custom_ui_font: String::new(),
            custom_mono_font: String::new(),
        }
    }
}

fn default_ui_font() -> String {
    "obel_mono".to_string()
}
fn default_mono_font() -> String {
    "jetbrains".to_string()
}
fn default_base_size() -> u16 {
    14
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum DensityMode {
    Compact,
    #[default]
    Balanced,
    Spacious,
}

impl DensityMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Compact => "compact",
            Self::Balanced => "balanced",
            Self::Spacious => "spacious",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SidebarMode {
    #[default]
    Fixed,
    IconRail,
    FloatingDock,
}

impl SidebarMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Fixed => "fixed",
            Self::IconRail => "icon_rail",
            Self::FloatingDock => "floating_dock",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ChatLayout {
    #[default]
    Editorial,
    BubbleSplit,
    TerminalStream,
    UiStacksAiColumn,
    ChatcnConversation,
}

impl ChatLayout {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Editorial => "editorial",
            Self::BubbleSplit => "bubble_split",
            Self::TerminalStream => "terminal_stream",
            Self::UiStacksAiColumn => "uistacks_ai_column",
            Self::ChatcnConversation => "chatcn_conversation",
        }
    }
}

fn default_app_zoom_percent() -> u16 {
    crate::constants::DEFAULT_APP_ZOOM_PERCENT
}

fn default_chat_zoom_percent() -> u16 {
    crate::constants::DEFAULT_CHAT_ZOOM_PERCENT
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LayoutCustomization {
    #[serde(default)]
    pub density: DensityMode,
    #[serde(default)]
    pub sidebar_mode: SidebarMode,
    #[serde(default)]
    pub chat_layout: ChatLayout,
    #[serde(default)]
    pub show_inspector: bool,
    /// Global app viewport zoom percentage (75..=150; drives native Tauri webview zoom on desktop & CSS zoom in browsers).
    #[serde(default = "default_app_zoom_percent")]
    pub app_zoom_percent: u16,
    /// Independent Chat page zoom percentage (80..=150; scales chat stream, markdown prose & composer).
    #[serde(default = "default_chat_zoom_percent")]
    pub chat_zoom_percent: u16,
}

impl Default for LayoutCustomization {
    fn default() -> Self {
        Self {
            density: DensityMode::default(),
            sidebar_mode: SidebarMode::default(),
            chat_layout: ChatLayout::default(),
            show_inspector: false,
            app_zoom_percent: default_app_zoom_percent(),
            chat_zoom_percent: default_chat_zoom_percent(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum MotionPreset {
    #[default]
    Snappy,
    FluidSpring,
    Reduced,
    Instant,
}

impl MotionPreset {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Snappy => "snappy",
            Self::FluidSpring => "fluid_spring",
            Self::Reduced => "reduced",
            Self::Instant => "instant",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum OrbStyle {
    LiquidHalo,
    FoxGeometric,
    FoxLine,
    FoxCute,
    FoxOrigami,
    FoxKitsune,
    FoxSide,
    FoxSleeping,
    FoxCrest,
    FoxCyber,
    ChatcnMotif,
    HalaskaOrb,
    LibrariesThinkingOrb,
    AicssOrb,
    // Legacy variants kept deserializable for backwards compatibility with older profiles
    IconBot,
    IconBrain,
    IconCpu,
    IconTerminal,
    IconZap,
    IconShield,
    IconActivity,
    IconBraces,
    IconGlobe,
    PulseRing,
    MatrixDot,
    MinimalDot,
    #[default]
    Hidden,
}

impl OrbStyle {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::LiquidHalo => "liquid_halo",
            Self::FoxGeometric => "fox_geometric",
            Self::FoxLine => "fox_line",
            Self::FoxCute => "fox_cute",
            Self::FoxOrigami => "fox_origami",
            Self::FoxKitsune => "fox_kitsune",
            Self::FoxSide => "fox_side",
            Self::FoxSleeping => "fox_sleeping",
            Self::FoxCrest => "fox_crest",
            Self::FoxCyber => "fox_cyber",
            Self::ChatcnMotif => "chatcn_motif",
            Self::HalaskaOrb => "halaska_orb",
            Self::LibrariesThinkingOrb => "libraries_thinking_orb",
            Self::AicssOrb => "aicss_orb",
            Self::IconBot => "icon_bot",
            Self::IconBrain => "icon_brain",
            Self::IconCpu => "icon_cpu",
            Self::IconTerminal => "icon_terminal",
            Self::IconZap => "icon_zap",
            Self::IconShield => "icon_shield",
            Self::IconActivity => "icon_activity",
            Self::IconBraces => "icon_braces",
            Self::IconGlobe => "icon_globe",
            Self::PulseRing => "pulse_ring",
            Self::MatrixDot => "matrix_dot",
            Self::MinimalDot => "minimal_dot",
            Self::Hidden => "hidden",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MotionCustomization {
    #[serde(default)]
    pub preset: MotionPreset,
    #[serde(default)]
    pub orb_style: OrbStyle,
    #[serde(default = "default_theme_transition")]
    pub theme_transition: String,
    #[serde(default = "default_theme_toggle_icon")]
    pub theme_toggle_icon: String,
    #[serde(default = "default_true_ui")]
    pub smooth_scroll: bool,
}

impl Default for MotionCustomization {
    fn default() -> Self {
        Self {
            preset: MotionPreset::default(),
            orb_style: OrbStyle::default(),
            theme_transition: default_theme_transition(),
            theme_toggle_icon: default_theme_toggle_icon(),
            smooth_scroll: true,
        }
    }
}

fn default_theme_transition() -> String {
    "circle-blur".to_string()
}
fn default_theme_toggle_icon() -> String {
    "default".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WidgetToggles {
    #[serde(default = "default_true_ui")]
    pub show_thinking: bool,
    #[serde(default = "default_true_ui")]
    pub show_cost_badges: bool,
    #[serde(default = "default_true_ui")]
    pub show_timestamps: bool,
    #[serde(default = "default_true_ui")]
    pub show_line_numbers: bool,
    #[serde(default = "default_true_ui")]
    pub show_shortcut_hints: bool,
}

impl Default for WidgetToggles {
    fn default() -> Self {
        Self {
            show_thinking: true,
            show_cost_badges: true,
            show_timestamps: true,
            show_line_numbers: true,
            show_shortcut_hints: true,
        }
    }
}

fn default_true_ui() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ComposerSlotConfig {
    #[serde(default = "default_composer_shell")]
    pub shell_variant: String,
    #[serde(default = "default_model_picker_style")]
    pub model_picker_style: String,
    #[serde(default = "default_model_trigger_chrome")]
    pub model_trigger_chrome: String,
    #[serde(default = "default_trigger_display_mode")]
    pub model_trigger_display: String,
    #[serde(default = "default_trigger_display_mode")]
    pub permission_trigger_display: String,
    #[serde(default = "default_trigger_display_mode")]
    pub zmode_trigger_display: String,
    #[serde(default = "default_true_ui")]
    pub model_picker_show_provider: bool,
    #[serde(default = "default_true_ui")]
    pub model_picker_show_icon: bool,
    #[serde(default = "default_model_picker_effort_display")]
    pub model_picker_effort_display: String,
    #[serde(default = "default_send_shape")]
    pub send_button_shape: String,
    #[serde(default = "default_send_icon")]
    pub send_button_icon: String,
    #[serde(default = "default_context_meter")]
    pub context_meter: String,
    #[serde(default = "default_context_meter_chrome")]
    pub context_meter_chrome: String,
    #[serde(default = "default_action_pills")]
    pub action_pills: String,
    #[serde(default = "default_border_animation")]
    pub border_animation: String,
    #[serde(default = "default_animation_trigger")]
    pub animation_trigger: String,
    #[serde(default = "default_beam_color_variant")]
    pub beam_color_variant: String,
    #[serde(default = "default_beam_strength")]
    pub beam_strength: f32,
    #[serde(default = "default_true_ui")]
    pub show_attach: bool,
    #[serde(default = "default_true_ui")]
    pub show_policy: bool,
    #[serde(default)]
    pub show_streaming_toggle: bool,
    #[serde(default = "default_true_ui")]
    pub show_thinking_control: bool,
    #[serde(default = "default_thinking_selector_style")]
    pub thinking_selector_style: String,
    #[serde(default = "default_connectors_strip_style")]
    pub connectors_strip_style: String,
    #[serde(default)]
    pub show_chat_mode_toggle: bool,
    #[serde(default = "default_chat_mode_toggle_style")]
    pub chat_mode_toggle_style: String,
    #[serde(default = "default_true_ui")]
    pub show_concise_toggle: bool,
    #[serde(default = "default_concise_button_style")]
    pub concise_button_style: String,
    #[serde(default = "default_concise_button_shape")]
    pub concise_button_shape: String,
    #[serde(default = "default_concise_button_chrome")]
    pub concise_button_chrome: String,
    #[serde(default)]
    pub concise_button_accent: String,
    #[serde(default = "default_inherit_str")]
    pub shell_border_style: String,
    #[serde(default = "default_inherit_str")]
    pub shell_bg_style: String,
    #[serde(default = "default_inherit_str")]
    pub shell_radius_style: String,
}

impl Default for ComposerSlotConfig {
    fn default() -> Self {
        Self {
            shell_variant: default_composer_shell(),
            model_picker_style: default_model_picker_style(),
            model_trigger_chrome: default_model_trigger_chrome(),
            model_trigger_display: default_trigger_display_mode(),
            permission_trigger_display: default_trigger_display_mode(),
            zmode_trigger_display: default_trigger_display_mode(),
            model_picker_show_provider: false,
            model_picker_show_icon: true,
            model_picker_effort_display: default_model_picker_effort_display(),
            send_button_shape: default_send_shape(),
            send_button_icon: default_send_icon(),
            context_meter: default_context_meter(),
            context_meter_chrome: default_context_meter_chrome(),
            action_pills: default_action_pills(),
            border_animation: default_border_animation(),
            animation_trigger: default_animation_trigger(),
            beam_color_variant: default_beam_color_variant(),
            beam_strength: default_beam_strength(),
            show_attach: true,
            show_policy: true,
            show_streaming_toggle: true,
            show_thinking_control: true,
            thinking_selector_style: default_thinking_selector_style(),
            connectors_strip_style: default_connectors_strip_style(),
            show_chat_mode_toggle: true,
            chat_mode_toggle_style: default_chat_mode_toggle_style(),
            show_concise_toggle: true,
            concise_button_style: default_concise_button_style(),
            concise_button_shape: default_concise_button_shape(),
            concise_button_chrome: default_concise_button_chrome(),
            concise_button_accent: String::new(),
            shell_border_style: default_inherit_str(),
            shell_bg_style: default_inherit_str(),
            shell_radius_style: default_inherit_str(),
        }
    }
}

fn default_inherit_str() -> String { "inherit".into() }

fn default_composer_shell() -> String { "beui_pro_input".into() }
fn default_model_picker_style() -> String { "drilldown".into() }
fn default_model_trigger_chrome() -> String { "bordered_filled".into() }
fn default_trigger_display_mode() -> String { "full".into() }
fn default_model_picker_effort_display() -> String { "hidden".into() }
fn default_send_shape() -> String { "rounded_square".into() }
fn default_send_icon() -> String { "arrow_up".into() }
fn default_context_meter() -> String { "kokonut_meter".into() }
fn default_context_meter_chrome() -> String { "minimal_bare".into() }
fn default_action_pills() -> String { "solid_chip".into() }
fn default_border_animation() -> String { "accent_orbit".into() }
fn default_animation_trigger() -> String { "while_working".into() }
fn default_beam_color_variant() -> String { "colorful".into() }
fn default_beam_strength() -> f32 { 0.7 }
fn default_concise_button_style() -> String { "minimal_ghost".into() }
fn default_concise_button_shape() -> String { "square".into() }
fn default_concise_button_chrome() -> String { "border_only".into() }
fn default_thinking_selector_style() -> String { "transitions_magnetic_slider".into() }
fn default_connectors_strip_style() -> String { "uistacks_strip".into() }
fn default_chat_mode_toggle_style() -> String { "uistacks_toggle".into() }

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LeftMenubarSlotConfig {
    #[serde(default = "default_sidebar_frame")]
    pub frame_style: String,
    #[serde(default = "default_new_session_style")]
    pub new_session_style: String,
    #[serde(default = "default_session_item_style")]
    pub session_item_style: String,
    #[serde(default = "default_true_ui")]
    pub show_telemetry_badge: bool,
    #[serde(default = "default_true_ui")]
    pub show_search: bool,
    #[serde(default = "default_true_ui")]
    pub show_projects: bool,
    #[serde(default = "default_inherit_str")]
    pub sidebar_border_style: String,
    #[serde(default = "default_inherit_str")]
    pub sidebar_bg_style: String,
    #[serde(default = "default_collapsed_rail_style")]
    pub collapsed_rail_style: String,
    #[serde(default)]
    pub show_chat_timestamps: bool,
    #[serde(default)]
    pub show_profile_menu: bool,
    #[serde(default = "default_profile_menu_style")]
    pub profile_menu_style: String,
}

impl Default for LeftMenubarSlotConfig {
    fn default() -> Self {
        Self {
            frame_style: default_sidebar_frame(),
            new_session_style: default_new_session_style(),
            session_item_style: default_session_item_style(),
            show_telemetry_badge: true,
            show_search: true,
            show_projects: true,
            sidebar_border_style: default_inherit_str(),
            sidebar_bg_style: default_inherit_str(),
            collapsed_rail_style: default_collapsed_rail_style(),
            show_chat_timestamps: false,
            show_profile_menu: false,
            profile_menu_style: default_profile_menu_style(),
        }
    }
}

fn default_sidebar_frame() -> String { "motion_brew_nav".into() }
fn default_new_session_style() -> String { "solid_primary".into() }
fn default_session_item_style() -> String { "minimal_text".into() }
fn default_collapsed_rail_style() -> String { "floating_pill".into() }
fn default_profile_menu_style() -> String { "motion_brew_profile".into() }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SurfaceChromeOverride {
    #[serde(default = "default_inherit_str")]
    pub border: String,
    #[serde(default = "default_inherit_str")]
    pub radius: String,
    #[serde(default = "default_inherit_str")]
    pub bg: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub border_width_px: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub border_color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radius_px: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bg_color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bg_opacity: Option<u8>,
}

impl Default for SurfaceChromeOverride {
    fn default() -> Self {
        Self {
            border: default_inherit_str(),
            radius: default_inherit_str(),
            bg: default_inherit_str(),
            border_width_px: None,
            border_color: None,
            radius_px: None,
            bg_color: None,
            bg_opacity: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RightMenubarSlotConfig {
    #[serde(default = "default_dock_style")]
    pub dock_style: String,
    #[serde(default = "default_dock_indicator")]
    pub active_indicator: String,
    #[serde(default = "default_true_ui")]
    pub show_search_button: bool,
    #[serde(default = "default_true_ui")]
    pub show_mode_toggle: bool,
    #[serde(default)]
    pub show_streaming_toggle: bool,
    #[serde(default)]
    pub show_zmode_control: bool,
    #[serde(default)]
    pub show_policy_control: bool,
    #[serde(default = "default_inherit_str")]
    pub dock_border_style: String,
    #[serde(default = "default_inherit_str")]
    pub dock_bg_style: String,
}

impl Default for RightMenubarSlotConfig {
    fn default() -> Self {
        Self {
            dock_style: default_dock_style(),
            active_indicator: default_dock_indicator(),
            show_search_button: true,
            show_mode_toggle: true,
            show_streaming_toggle: false,
            show_zmode_control: false,
            show_policy_control: false,
            dock_border_style: default_inherit_str(),
            dock_bg_style: default_inherit_str(),
        }
    }
}

fn default_dock_style() -> String { "glass_pill".into() }
fn default_dock_indicator() -> String { "side_bar".into() }

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatPageSlotConfig {
    #[serde(default = "default_chat_background")]
    pub background: String,
    #[serde(default = "default_content_width")]
    pub content_width: String,
    #[serde(default = "default_user_bubble")]
    pub user_bubble: String,
    #[serde(default = "default_model_badge_style")]
    pub model_badge_style: String,
    #[serde(default = "default_thinking_style")]
    pub thinking_style: String,
    #[serde(default = "default_tool_card_style")]
    pub tool_card_style: String,
    #[serde(default = "default_true_ui")]
    pub show_avatars: bool,
    #[serde(default = "default_agent_avatar_frame")]
    pub agent_avatar_frame: String,
    #[serde(default)]
    pub agent_avatar_color: String,
    #[serde(default = "default_user_avatar")]
    pub user_avatar: String,
    #[serde(default = "default_user_avatar_frame")]
    pub user_avatar_frame: String,
    #[serde(default)]
    pub user_avatar_color: String,
    #[serde(default = "default_scroller_style")]
    pub scroller_style: String,
    #[serde(default = "default_streaming_style")]
    pub streaming_style: String,
    #[serde(default = "default_emphasis_style")]
    pub emphasis_style: String,
    #[serde(default = "default_heading_style")]
    pub heading_style: String,
    #[serde(default = "default_approval_style")]
    pub approval_style: String,
    #[serde(default = "default_activity_style")]
    pub activity_style: String,
    #[serde(default = "default_loader_variant")]
    pub loader_variant: String,
    #[serde(default = "default_loading_style")]
    pub loading_style: String,
    #[serde(default = "default_message_actions_style")]
    pub message_actions_style: String,
    #[serde(default = "default_diff_style")]
    pub diff_style: String,
    #[serde(default = "default_shell_style")]
    pub shell_style: String,
    #[serde(default = "default_code_block_style")]
    pub code_block_style: String,
    #[serde(default = "default_error_state_style")]
    pub error_state_style: String,
    #[serde(default = "default_stopped_run_style")]
    pub stopped_run_style: String,
    #[serde(default = "default_file_tree_style")]
    pub file_tree_style: String,
    #[serde(default = "default_web_search_style")]
    pub web_search_style: String,
    #[serde(default = "default_true_ui")]
    pub show_day_separators: bool,
    #[serde(default = "default_true_ui")]
    pub show_citations: bool,
    #[serde(default = "default_citations_style")]
    pub citations_style: String,
    #[serde(default = "default_token_format")]
    pub token_format: String,
    #[serde(default = "default_skill_badge_style")]
    pub skill_badge_style: String,
    #[serde(default = "default_skill_badge_placement")]
    pub skill_badge_placement: String,
    #[serde(default = "default_task_list_style")]
    pub task_list_style: String,
    #[serde(default = "default_question_style")]
    pub question_style: String,
    #[serde(default = "default_restore_points_style")]
    pub restore_points_style: String,
    #[serde(default = "default_execution_flow_mode")]
    pub execution_flow_mode: String,
    #[serde(default = "default_chain_card_style")]
    pub chain_card_style: String,
    #[serde(default = "default_chain_border_style")]
    pub chain_border_style: String,
    #[serde(default = "default_chain_bg_fill")]
    pub chain_bg_fill: String,
    #[serde(default = "default_chain_connector_style")]
    pub chain_connector_style: String,
    #[serde(default = "default_true_ui")]
    pub show_intermediate_notes: bool,
    #[serde(default = "default_true_ui")]
    pub chain_auto_expand_live: bool,
    #[serde(default = "default_true_ui")]
    pub chain_default_open: bool,
    #[serde(default = "default_divider_style")]
    pub divider_style: String,
    #[serde(default = "default_markdown_style")]
    pub markdown_style: String,
    #[serde(default = "default_notice_banner_style")]
    pub notice_banner_style: String,
    #[serde(default = "default_selection_toolbar_style")]
    pub selection_toolbar_style: String,
    #[serde(default = "default_rich_blocks_style")]
    pub rich_blocks_style: String,
    #[serde(default = "default_chat_style_preset")]
    pub chat_style_preset: String,
    #[serde(default = "default_welcome_layout")]
    pub welcome_layout: String,
    #[serde(default = "default_welcome_starter_style")]
    pub welcome_starter_style: String,
    #[serde(default = "default_true_ui")]
    pub welcome_show_glow: bool,
    #[serde(default = "default_chat_header_style")]
    pub chat_header_style: String,
    #[serde(default = "default_chat_header_border")]
    pub chat_header_border: String,
    #[serde(default = "default_chat_header_bg")]
    pub chat_header_bg: String,
    #[serde(default = "default_turn_spacing")]
    pub turn_spacing: String,
    #[serde(default = "default_prose_density")]
    pub prose_density: String,
    #[serde(default)]
    pub show_user_label: bool,
    #[serde(default = "default_inherit_str")]
    pub assistant_surface_border: String,
    #[serde(default = "default_inherit_str")]
    pub assistant_surface_bg: String,
    #[serde(default = "default_inherit_str")]
    pub assistant_surface_radius: String,
    #[serde(default = "default_inherit_str")]
    pub user_bubble_border: String,
    #[serde(default = "default_inherit_str")]
    pub user_bubble_bg: String,
    #[serde(default = "default_inherit_str")]
    pub chain_radius_style: String,
    #[serde(default = "default_turn_spacing")]
    pub chain_padding_style: String,
    #[serde(default = "default_true_ui")]
    pub chain_collapse_on_complete: bool,
    #[serde(default = "default_split_cards_layout")]
    pub split_cards_layout: String,
    #[serde(default = "default_inherit_str")]
    pub element_border_style: String,
    #[serde(default = "default_inherit_str")]
    pub element_bg_style: String,
    #[serde(default)]
    pub code_wrap_lines: bool,
    #[serde(default = "default_agent_flow_pillar")]
    pub agent_flow_pillar: String,
    #[serde(default = "default_mode_indicator_style")]
    pub mode_indicator_style: String,
    #[serde(default = "default_mode_float_menu_style")]
    pub mode_float_menu_style: String,
    #[serde(default = "default_mode_float_menu_position")]
    pub mode_float_menu_position: String,
    #[serde(default = "default_inherit_str")]
    pub memory_badge_style: String,
    #[serde(default = "default_inherit_str")]
    pub memory_badge_placement: String,
    #[serde(default = "default_timestamp_format")]
    pub timestamp_format: String,
    #[serde(default)]
    pub artifact_styles: BTreeMap<String, String>,
    #[serde(default)]
    pub component_chrome: BTreeMap<String, SurfaceChromeOverride>,
    // ─── Official ChatCN Chat Page & Composer Fields ─────────────────────────
    #[serde(default = "default_chatcn_mode")]
    pub chatcn_mode: String,
    #[serde(default = "default_chatcn_message_layout")]
    pub chatcn_message_layout: String,
    #[serde(default = "default_chatcn_reasoning_variant")]
    pub chatcn_reasoning_variant: String,
    #[serde(default = "default_chatcn_reasoning_live_visibility")]
    pub chatcn_reasoning_live_visibility: String,
    #[serde(default = "default_chatcn_tool_variant")]
    pub chatcn_tool_variant: String,
    #[serde(default = "default_chatcn_tool_status_style")]
    pub chatcn_tool_status_style: String,
    #[serde(default = "default_true_ui")]
    pub chatcn_tool_status_show_duration: bool,
    #[serde(default = "default_chatcn_thinking_variant")]
    pub chatcn_thinking_variant: String,
    #[serde(default = "default_chatcn_run_status_variant")]
    pub chatcn_run_status_variant: String,
    #[serde(default = "default_chatcn_markdown_density")]
    pub chatcn_markdown_density: String,
    #[serde(default = "default_true_ui")]
    pub chatcn_streaming_cadence: bool,
    #[serde(default = "default_true_ui")]
    pub chatcn_streaming_caret: bool,
    #[serde(default = "default_chatcn_composer_variant")]
    pub chatcn_composer_variant: String,
    #[serde(default = "default_chatcn_composer_width")]
    pub chatcn_composer_width: String,
    #[serde(default = "default_chatcn_send_button_shape")]
    pub chatcn_send_button_shape: String,
    #[serde(default = "default_chatcn_context_meter_variant")]
    pub chatcn_context_meter_variant: String,
    #[serde(default = "default_chatcn_empty_state_align")]
    pub chatcn_empty_state_align: String,
    #[serde(default = "default_chatcn_suggestions_variant")]
    pub chatcn_suggestions_variant: String,
    #[serde(default)]
    pub chatcn_show_avatars: bool,
    #[serde(default)]
    pub chatcn_show_meta: bool,
    #[serde(default)]
    pub chatcn_code_line_numbers: bool,
    #[serde(default)]
    pub chatcn_code_wrap: bool,
    #[serde(default = "default_true_ui")]
    pub chatcn_show_permission_mode: bool,
    #[serde(default = "default_true_ui")]
    pub chatcn_show_zmode: bool,
    #[serde(default = "default_true_ui")]
    pub chatcn_show_context_meter: bool,
    // ─── ChatCN Surface Chrome (Borders, Corners, Backgrounds) ───────────────
    #[serde(default = "default_chatcn_border_style")]
    pub chatcn_border_style: String,
    #[serde(default = "default_chatcn_corner_style")]
    pub chatcn_corner_style: String,
    #[serde(default = "default_chatcn_surface_bg")]
    pub chatcn_surface_bg: String,
    #[serde(default = "default_inherit_str")]
    pub chatcn_composer_border: String,
    #[serde(default = "default_inherit_str")]
    pub chatcn_composer_corners: String,
    #[serde(default = "default_inherit_str")]
    pub chatcn_composer_bg: String,
    // ─── ChatCN Full Component Suite Controls ────────────────────────────────
    #[serde(default = "default_true_ui")]
    pub chatcn_specialized_tools: bool,
    #[serde(default)]
    pub chatcn_trace_grouping: bool,
    #[serde(default = "default_chatcn_trace_density")]
    pub chatcn_trace_density: String,
    #[serde(default = "default_true_ui")]
    pub chatcn_show_feedback: bool,
    #[serde(default = "default_chatcn_feedback_mode")]
    pub chatcn_feedback_mode: String,
    #[serde(default = "default_true_ui")]
    pub chatcn_show_read_aloud: bool,
    #[serde(default)]
    pub chatcn_show_cost_display: bool,
    #[serde(default = "default_chatcn_cost_variant")]
    pub chatcn_cost_variant: String,
    #[serde(default = "default_true_ui")]
    pub chatcn_show_sources: bool,
    #[serde(default = "default_true_ui")]
    pub chatcn_show_memory_chips: bool,
    #[serde(default = "default_true_ui")]
    pub chatcn_show_inline_chips: bool,
    #[serde(default = "default_true_ui")]
    pub chatcn_show_message_actions: bool,
    #[serde(default = "default_true_ui")]
    pub chatcn_show_scroll_to_bottom: bool,
    #[serde(default = "default_true_ui")]
    pub chatcn_show_dividers: bool,
    #[serde(default = "default_true_ui")]
    pub chatcn_show_checkpoints: bool,
    #[serde(default = "default_true_ui")]
    pub chatcn_show_system_notices: bool,
    #[serde(default = "default_true_ui")]
    pub chatcn_show_safety_notices: bool,
    #[serde(default = "default_true_ui")]
    pub chatcn_show_agent_notifications: bool,
    #[serde(default = "default_true_ui")]
    pub chatcn_show_plan: bool,
    #[serde(default = "default_turn_artifact_placement")]
    pub chatcn_plan_placement: String,
    #[serde(default = "default_turn_artifact_placement")]
    pub chatcn_brainstorm_placement: String,
    #[serde(default = "default_turn_artifact_placement")]
    pub chatcn_changed_files_placement: String,
    #[serde(default = "default_chatcn_clarification_trace_style")]
    pub chatcn_clarification_trace_style: String,
    #[serde(default = "default_true_ui")]
    pub chatcn_enable_prompt_cards: bool,
    #[serde(default = "default_chatcn_prompt_card_variant")]
    pub chatcn_prompt_card_variant: String,
    #[serde(default = "default_chatcn_zcraft_card_variant")]
    pub chatcn_zcraft_card_variant: String,
    #[serde(default = "default_chatcn_zcraft_icon_style")]
    pub chatcn_zcraft_icon_style: String,
    #[serde(default = "default_true_ui")]
    pub chatcn_media_gen_enabled: bool,
    #[serde(default = "default_true_ui")]
    pub chatcn_image_gen_enabled: bool,
    #[serde(default = "default_chatcn_image_gen_variant")]
    pub chatcn_image_gen_variant: String,
    #[serde(default = "default_chatcn_media_gen_size")]
    pub chatcn_image_gen_size: String,
    #[serde(default = "default_chatcn_media_badge_visibility")]
    pub chatcn_image_gen_badge_visibility: String,
    #[serde(default = "default_true_ui")]
    pub chatcn_image_gen_interactive: bool,
    #[serde(default = "default_true_ui")]
    pub chatcn_image_gen_show_prompt: bool,
    #[serde(default = "default_true_ui")]
    pub chatcn_video_gen_enabled: bool,
    #[serde(default = "default_chatcn_video_gen_variant")]
    pub chatcn_video_gen_variant: String,
    #[serde(default = "default_chatcn_video_player_style")]
    pub chatcn_video_player_style: String,
    #[serde(default = "default_chatcn_media_gen_size")]
    pub chatcn_video_gen_size: String,
    #[serde(default = "default_chatcn_media_badge_visibility")]
    pub chatcn_video_gen_badge_visibility: String,
    #[serde(default = "default_true_ui")]
    pub chatcn_video_gen_interactive: bool,
    #[serde(default = "default_true_ui")]
    pub chatcn_video_gen_show_prompt: bool,
    #[serde(default = "default_chatcn_media_gen_size")]
    pub chatcn_media_gen_size: String,
    #[serde(default = "default_true_ui")]
    pub chatcn_media_gen_interactive: bool,
    #[serde(default = "default_true_ui")]
    pub chatcn_media_gen_show_prompt: bool,
    #[serde(default = "default_true_ui")]
    pub chatcn_show_todo_list: bool,
    #[serde(default = "default_todo_drawer_max_rows")]
    pub todo_drawer_max_rows: u8,
    #[serde(default = "default_true_ui")]
    pub todo_drawer_auto_hide_done: bool,
    #[serde(default = "default_composer_queue_style")]
    pub composer_queue_style: String,
    #[serde(default = "default_true_ui")]
    pub composer_drawer_auto_expand_blocking: bool,
    #[serde(default = "default_true_ui")]
    pub composer_drawer_show_switcher: bool,
    #[serde(default = "default_composer_drawer_switcher_style")]
    pub composer_drawer_switcher_style: String,
    #[serde(default)]
    pub composer_drawer_header_divider: bool,
    #[serde(default = "default_composer_drawer_animation")]
    pub composer_drawer_animation: String,
    #[serde(default = "default_composer_drawer_button_shape")]
    pub composer_drawer_button_shape: String,
    #[serde(default = "default_composer_drawer_button_style")]
    pub composer_drawer_button_style: String,
    #[serde(default = "default_composer_drawer_button_size")]
    pub composer_drawer_button_size: String,
    #[serde(default = "default_true_ui")]
    pub chatcn_show_subagents: bool,
    #[serde(default = "default_true_ui")]
    pub chatcn_show_commit_cards: bool,
    #[serde(default = "default_true_ui")]
    pub chatcn_enable_math: bool,
    #[serde(default = "default_true_ui")]
    pub chatcn_enable_mermaid: bool,
    #[serde(default = "default_true_ui")]
    pub chatcn_enable_json_viewer: bool,
    #[serde(default = "default_true_ui")]
    pub chatcn_enable_ansi: bool,
    #[serde(default = "default_chatcn_file_card_variant")]
    pub chatcn_file_card_variant: String,
    #[serde(default = "default_chatcn_agent_card_variant")]
    pub chatcn_agent_card_variant: String,
    #[serde(default = "default_chatcn_rate_limit_variant")]
    pub chatcn_rate_limit_variant: String,
    // ─── Agent Tree Rail & Worked-For Disclosure Controls ────────────────────
    #[serde(default = "default_agent_tree_rail_style")]
    pub agent_tree_rail_style: String,
    #[serde(default = "default_agent_tree_rail_animation")]
    pub agent_tree_rail_animation: String,
    #[serde(default = "default_true_ui")]
    pub agent_tree_show_icons: bool,
    #[serde(default = "default_true_ui")]
    pub agent_tree_show_durations: bool,
    #[serde(default = "default_agent_tree_density")]
    pub agent_tree_density: String,
    #[serde(default = "default_worked_for_style")]
    pub worked_for_style: String,
    #[serde(default = "default_true_ui")]
    pub worked_for_show_duration: bool,
    #[serde(default = "default_true_ui")]
    pub worked_for_show_summary: bool,
    #[serde(default)]
    pub worked_for_default_open: bool,
    #[serde(default = "default_true_ui")]
    pub chatcn_show_attach_button: bool,
    #[serde(default = "default_true_ui")]
    pub chatcn_show_model_picker: bool,
    // ─── Separated Thinking Animation, Loader Bar & Live State Controls ──────
    #[serde(default = "default_true_ui")]
    pub chatcn_thinking_show_loader: bool,
    #[serde(default = "default_chatcn_thinking_loader_style")]
    pub chatcn_thinking_loader_style: String,
    #[serde(default = "default_true_ui")]
    pub chatcn_matrix_rounded: bool,
    #[serde(default = "default_chatcn_thinking_loader_speed")]
    pub chatcn_thinking_loader_speed: String,
    #[serde(default = "default_chatcn_thinking_loader_dot_tone")]
    pub chatcn_thinking_loader_dot_tone: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chatcn_thinking_loader_active_color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chatcn_thinking_loader_base_color: Option<String>,
    #[serde(default = "default_true_ui")]
    pub chatcn_run_status_show_icon: bool,
    #[serde(default = "default_true_ui")]
    pub chatcn_run_status_show_timer: bool,
    #[serde(default)]
    pub chatcn_run_status_show_loader: bool,
    // ─── Composer Menus & Popover Motion ─────────────────────────────────────
    #[serde(default = "default_composer_menu_animation")]
    pub composer_menu_animation: String,
    #[serde(default = "default_composer_menu_density")]
    pub composer_menu_density: String,
    // ─── AI Elements & Component Variant Selectors ───────────────────────────
    #[serde(default = "default_chatcn_mode_switcher_variant")]
    pub chatcn_mode_switcher_variant: String,
    #[serde(default = "default_chatcn_inline_code_variant")]
    pub chatcn_inline_code_variant: String,
    #[serde(default = "default_chatcn_table_variant")]
    pub chatcn_table_variant: String,
    #[serde(default = "default_chatcn_snippet_variant")]
    pub chatcn_snippet_variant: String,
    #[serde(default = "default_chatcn_changed_files_variant")]
    pub chatcn_changed_files_variant: String,
    #[serde(default = "default_chatcn_test_results_variant")]
    pub chatcn_test_results_variant: String,
    #[serde(default = "default_chatcn_stack_trace_variant")]
    pub chatcn_stack_trace_variant: String,
    #[serde(default = "default_chatcn_plan_variant")]
    pub chatcn_plan_variant: String,
    #[serde(default = "default_chatcn_task_variant")]
    pub chatcn_task_variant: String,
    #[serde(default = "default_chatcn_checkpoint_variant")]
    pub chatcn_checkpoint_variant: String,
    #[serde(default = "default_chatcn_commit_variant")]
    pub chatcn_commit_variant: String,
    #[serde(default = "default_chatcn_questionnaire_variant")]
    pub chatcn_questionnaire_variant: String,
    #[serde(default = "default_chatcn_research_variant")]
    pub chatcn_research_variant: String,
    #[serde(default = "default_chatcn_retrieved_chunks_variant")]
    pub chatcn_retrieved_chunks_variant: String,
    #[serde(default = "default_chatcn_follow_ups_variant")]
    pub chatcn_follow_ups_variant: String,
    #[serde(default = "default_chatcn_confirmation_variant")]
    pub chatcn_confirmation_variant: String,
    #[serde(default = "default_chatcn_background_run_variant")]
    pub chatcn_background_run_variant: String,
    #[serde(default = "default_chatcn_generation_stats_variant")]
    pub chatcn_generation_stats_variant: String,
    #[serde(default = "default_ai_elements_artifact_variant")]
    pub ai_elements_artifact_variant: String,
    #[serde(default = "default_ai_elements_file_tree_variant")]
    pub ai_elements_file_tree_variant: String,
    #[serde(default = "default_ai_elements_inspector_variant")]
    pub ai_elements_inspector_variant: String,
    // ─── Classic Top Assistant Header, Granular Turn Telemetry & Split Avatars ─
    #[serde(default = "default_true_ui")]
    pub show_assistant_header: bool,
    #[serde(default)]
    pub show_header_timestamp: bool,
    #[serde(default = "default_turn_meta_model_position")]
    pub turn_meta_model_position: String,
    #[serde(default = "default_true_ui")]
    pub turn_meta_show_tokens: bool,
    #[serde(default = "default_true_ui")]
    pub turn_meta_show_cached: bool,
    #[serde(default = "default_true_ui")]
    pub turn_meta_show_cost: bool,
    #[serde(default = "default_true_ui")]
    pub turn_meta_show_duration: bool,
    #[serde(default = "default_true_ui")]
    pub turn_meta_show_timestamp: bool,
    #[serde(default = "default_true_ui")]
    pub show_agent_avatar: bool,
    #[serde(default)]
    pub show_user_avatar: bool,
    // ─── shadcn & UIStacks Component Variants ─────────────────────────────────
    #[serde(default = "default_chatcn_trace_variant")]
    pub chatcn_trace_variant: String,
    #[serde(default = "default_uistacks_connectors_variant")]
    pub uistacks_connectors_variant: String,
    #[serde(default)]
    pub chatcn_show_connectors_strip: bool,
    #[serde(default = "default_uistacks_review_stack_variant")]
    pub uistacks_review_stack_variant: String,
    #[serde(default = "default_uistacks_redacted_mode")]
    pub uistacks_redacted_mode: String,
    #[serde(default = "default_uistacks_chat_search_variant")]
    pub uistacks_chat_search_variant: String,
    #[serde(default)]
    pub chatcn_show_chat_search: bool,
    #[serde(default = "default_uistacks_prompt_attachments_style")]
    pub uistacks_prompt_attachments_style: String,
    #[serde(default = "default_uistacks_mention_prompt_style")]
    pub uistacks_mention_prompt_style: String,
    // ─── Separated User/Agent Surfaces, Context Menu, Composer Loader & Extra Kits ─
    #[serde(default = "default_agent_message_layout")]
    pub agent_message_layout: String,
    #[serde(default = "default_context_meter_menu_style")]
    pub context_meter_menu_style: String,
    #[serde(default = "default_composer_loader_style")]
    pub composer_loader_style: String,
    #[serde(default = "default_thinking_orb_state")]
    pub thinking_orb_state: String,
    #[serde(default = "default_send_button_effect")]
    pub send_button_effect: String,
    #[serde(default = "default_inline_chip_style")]
    pub inline_chip_style: String,
    #[serde(default = "default_agent_tree_rail_color_tone")]
    pub agent_tree_rail_color_tone: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_tree_rail_color: Option<String>,
    #[serde(default = "default_chatcn_tool_bash_variant")]
    pub chatcn_tool_bash_variant: String,
    #[serde(default = "default_chatcn_tool_web_search_variant")]
    pub chatcn_tool_web_search_variant: String,
    #[serde(default = "default_chatcn_memory_chip_variant")]
    pub chatcn_memory_chip_variant: String,
    #[serde(default = "default_chatcn_error_state_variant")]
    pub chatcn_error_state_variant: String,
    // ─── Separated Active Rim Loader, Activity Badges & Independent Chat Primitives ─
    #[serde(default = "default_composer_loader_color_tone")]
    pub composer_loader_color_tone: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub composer_loader_color_primary: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub composer_loader_color_secondary: Option<String>,
    #[serde(default = "default_composer_loader_speed")]
    pub composer_loader_speed: String,
    #[serde(default = "default_composer_loader_strength")]
    pub composer_loader_strength: f32,
    #[serde(default = "default_true_ui")]
    pub show_skill_badges: bool,
    #[serde(default = "default_true_ui")]
    pub show_graph_badges: bool,
    #[serde(default = "default_true_ui")]
    pub show_vault_badges: bool,
    #[serde(default = "default_true_ui")]
    pub chatcn_show_changed_files: bool,
    #[serde(default = "default_true_ui")]
    pub chatcn_show_brainstorm_cards: bool,
    #[serde(default)]
    pub chatcn_show_orchestrator_strip: bool,
    #[serde(default = "default_link_hover_style")]
    pub link_hover_style: String,
    #[serde(default = "default_checkbox_style")]
    pub chat_checkbox_style: String,
    #[serde(default = "default_chat_scrollbar_style")]
    pub chat_scrollbar_style: String,
    #[serde(default = "default_chat_scrollbar_side")]
    pub chat_scrollbar_side: String,
    #[serde(default = "default_chat_scrollbar_width_px")]
    pub chat_scrollbar_width_px: u8,
    #[serde(default = "default_chat_scroll_indicator")]
    pub chat_scroll_indicator: String,
    #[serde(default = "default_chat_tooltip_style")]
    pub chat_tooltip_style: String,
    #[serde(default = "default_tooltip_shape")]
    pub chat_tooltip_shape: String,
    #[serde(default = "default_tooltip_motion")]
    pub chat_tooltip_motion: String,
    #[serde(default = "default_true_ui")]
    pub chat_show_hover_hints: bool,
    #[serde(default = "default_popover_style")]
    pub chat_popover_style: String,
    #[serde(default = "default_vertical_stream_style")]
    pub vertical_stream_style: String,
    #[serde(default = "default_activity_badges_position")]
    pub activity_badges_position: String,
    #[serde(default = "default_true_ui")]
    pub show_workflow_badges: bool,
    #[serde(default = "default_chatcn_trace_group_variant")]
    pub chatcn_trace_group_variant: String,
    #[serde(default = "default_chatcn_system_notice_variant")]
    pub chatcn_system_notice_variant: String,
    #[serde(default = "default_chatcn_safety_notice_variant")]
    pub chatcn_safety_notice_variant: String,
    #[serde(default = "default_chatcn_agent_notification_variant")]
    pub chatcn_agent_notification_variant: String,
    #[serde(default = "default_composer_cursor_style")]
    pub composer_cursor_style: String,
    #[serde(default = "default_composer_cursor_speed")]
    pub composer_cursor_speed: String,
    #[serde(default = "default_composer_input_animation")]
    pub composer_input_animation: String,
    #[serde(default = "default_composer_focus_style")]
    pub composer_focus_style: String,
    #[serde(default = "default_composer_focus_color")]
    pub composer_focus_color: String,
    #[serde(default = "default_composer_focus_custom_color", skip_serializing_if = "Option::is_none")]
    pub composer_focus_custom_color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub composer_focus_secondary_color: Option<String>,
    #[serde(default = "default_composer_focus_speed")]
    pub composer_focus_speed: String,
    #[serde(default = "default_true_ui")]
    pub composer_focus_gradient: bool,
    #[serde(default = "default_true_ui")]
    pub composer_focus_glow: bool,
    #[serde(default = "default_composer_focus_width_px")]
    pub composer_focus_width_px: f32,
    #[serde(default = "default_composer_focus_intensity")]
    pub composer_focus_intensity: String,
    #[serde(default = "default_true_ui")]
    pub composer_loader_gradient: bool,
    #[serde(default = "default_true_ui")]
    pub composer_loader_glow: bool,
    #[serde(default = "default_chatcn_sources_variant")]
    pub chatcn_sources_variant: String,
    #[serde(default = "default_composer_backdrop_style")]
    pub composer_backdrop_style: String,
    #[serde(default = "default_composer_backdrop_blur_px")]
    pub composer_backdrop_blur_px: u8,
    #[serde(default = "default_true_ui")]
    pub composer_backdrop_shadow: bool,
    #[serde(default = "default_composer_backdrop_shadow_density")]
    pub composer_backdrop_shadow_density: u8,
    #[serde(default = "default_composer_backdrop_top_height_px")]
    pub composer_backdrop_top_height_px: u8,
    #[serde(default = "default_chat_page_max_width_px")]
    pub chat_page_max_width_px: u16,
    #[serde(default = "default_chatcn_streaming_caret_style")]
    pub chatcn_streaming_caret_style: String,
    #[serde(default = "default_chatcn_read_aloud_variant")]
    pub chatcn_read_aloud_variant: String,
    #[serde(default = "default_prompt_attach_variant")]
    pub prompt_attach_variant: String,
    #[serde(default = "default_prompt_permission_variant")]
    pub prompt_permission_variant: String,
    #[serde(default = "default_chatcn_math_variant")]
    pub chatcn_math_variant: String,
    #[serde(default = "default_chatcn_mermaid_variant")]
    pub chatcn_mermaid_variant: String,
    #[serde(default = "default_chatcn_json_viewer_variant")]
    pub chatcn_json_viewer_variant: String,
    #[serde(default = "default_chatcn_ansi_output_variant")]
    pub chatcn_ansi_output_variant: String,
    #[serde(default = "default_chatcn_subagent_variant")]
    pub chatcn_subagent_variant: String,
    #[serde(default = "default_chatcn_handoff_variant")]
    pub chatcn_handoff_variant: String,
    #[serde(default = "default_chatcn_reasoning_stream_style")]
    pub chatcn_reasoning_stream_style: String,
    #[serde(default = "default_chatcn_tool_code_exec_variant")]
    pub chatcn_tool_code_exec_variant: String,
    #[serde(default = "default_chatcn_tool_file_read_variant")]
    pub chatcn_tool_file_read_variant: String,
    #[serde(default = "default_chatcn_tool_search_code_variant")]
    pub chatcn_tool_search_code_variant: String,
    #[serde(default = "default_chatcn_tool_browser_variant")]
    pub chatcn_tool_browser_variant: String,
    #[serde(default = "default_chatcn_tool_fallback_variant")]
    pub chatcn_tool_fallback_variant: String,
    #[serde(default = "default_worked_for_group_style")]
    pub worked_for_thoughts_style: String,
    #[serde(default = "default_worked_for_group_style")]
    pub worked_for_activity_style: String,
    #[serde(default = "default_composer_attachments_variant")]
    pub composer_attachments_variant: String,
    #[serde(default = "default_true_ui")]
    pub composer_attachments_show_size: bool,
    #[serde(default = "default_true_ui")]
    pub composer_autocomplete_enabled: bool,
    #[serde(default = "default_composer_autocomplete_style")]
    pub composer_autocomplete_style: String,
    #[serde(default = "default_composer_autocomplete_opacity")]
    pub composer_autocomplete_opacity: u8,
    #[serde(default = "default_composer_autocomplete_hint")]
    pub composer_autocomplete_hint: String,
    #[serde(default = "default_true_ui")]
    pub chatcn_show_voice_mic: bool,
    #[serde(default = "default_prompt_voice_mic_variant")]
    pub prompt_voice_mic_variant: String,
    #[serde(default = "default_prompt_voice_mic_animation")]
    pub prompt_voice_mic_animation: String,
    #[serde(default = "default_prompt_voice_mic_idle_icon")]
    pub prompt_voice_mic_idle_icon: String,
    #[serde(default = "default_prompt_voice_mic_active_icon")]
    pub prompt_voice_mic_active_icon: String,
    #[serde(default = "default_prompt_voice_flow_style")]
    pub prompt_voice_flow_style: String,
    #[serde(default)]
    pub prompt_voice_mode_toggle: bool,
    #[serde(default = "default_agent_phase_vocabulary")]
    pub agent_phase_vocabulary: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub agent_phase_custom_words: BTreeMap<String, String>,
    // ─── v0.1.182 Custom Labels, Scroller, Greeting, Attach & Send Icons ─────
    #[serde(default = "default_worked_for_label_preset")]
    pub worked_for_label_preset: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worked_for_custom_label: Option<String>,
    #[serde(default = "default_agent_activity_label_preset")]
    pub agent_activity_label_preset: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_activity_custom_label: Option<String>,
    #[serde(default = "default_scroll_to_bottom_style")]
    pub scroll_to_bottom_style: String,
    #[serde(default = "default_scroll_to_bottom_icon")]
    pub scroll_to_bottom_icon: String,
    #[serde(default = "default_scroll_to_bottom_position")]
    pub scroll_to_bottom_position: String,
    #[serde(default = "default_empty_greeting_mode")]
    pub empty_greeting_mode: String,
    #[serde(default)]
    pub empty_greeting_show_name: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub empty_greeting_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub empty_greeting_title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub empty_greeting_subtitle: Option<String>,
    #[serde(default = "default_starter_suggestions_mode")]
    pub starter_suggestions_mode: String,
    #[serde(default = "default_prompt_attach_icon")]
    pub prompt_attach_icon: String,
    #[serde(default = "default_chatcn_send_button_icon")]
    pub chatcn_send_button_icon: String,
    // ─── v0.1.187 Animated Chat Background Skins, Custom Image & Persona Subtitles ──
    #[serde(default = "default_chat_background_skin")]
    pub background_skin: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background_image_url: Option<String>,
    #[serde(default = "default_chat_background_opacity")]
    pub background_opacity: u8,
    #[serde(default)]
    pub background_blur_px: u8,
    #[serde(default = "default_chat_background_scrim")]
    pub background_scrim: u8,
    #[serde(default = "default_chat_background_motion_speed")]
    pub background_motion_speed: String,
    #[serde(default = "default_empty_subtitle_variant")]
    pub empty_subtitle_variant: String,
    #[serde(default = "default_empty_greeting_animation")]
    pub empty_greeting_animation: String,
    #[serde(default = "default_true_ui")]
    pub empty_greeting_allow_agent: bool,
    #[serde(default = "default_fabrickit_more_trigger_style")]
    pub fabrickit_more_trigger_style: String,
    #[serde(default = "default_fabrickit_more_menu_style")]
    pub fabrickit_more_menu_style: String,
    #[serde(default = "default_prompt_attach_menu_style")]
    pub prompt_attach_menu_style: String,
    #[serde(default = "default_true_ui")]
    pub prompt_attach_menu_show_uploads: bool,
    #[serde(default = "default_true_ui")]
    pub prompt_attach_menu_show_workspace: bool,
    #[serde(default = "default_true_ui")]
    pub prompt_attach_menu_show_context: bool,
}

impl Default for ChatPageSlotConfig {
    fn default() -> Self {
        Self {
            background: default_chat_background(),
            content_width: default_content_width(),
            user_bubble: default_user_bubble(),
            model_badge_style: default_model_badge_style(),
            thinking_style: default_thinking_style(),
            tool_card_style: default_tool_card_style(),
            show_avatars: true,
            agent_avatar_frame: default_agent_avatar_frame(),
            agent_avatar_color: String::new(),
            user_avatar: default_user_avatar(),
            user_avatar_frame: default_user_avatar_frame(),
            user_avatar_color: String::new(),
            scroller_style: default_scroller_style(),
            streaming_style: default_streaming_style(),
            emphasis_style: default_emphasis_style(),
            heading_style: default_heading_style(),
            approval_style: default_approval_style(),
            activity_style: default_activity_style(),
            loader_variant: default_loader_variant(),
            loading_style: default_loading_style(),
            message_actions_style: default_message_actions_style(),
            diff_style: default_diff_style(),
            shell_style: default_shell_style(),
            code_block_style: default_code_block_style(),
            error_state_style: default_error_state_style(),
            stopped_run_style: default_stopped_run_style(),
            file_tree_style: default_file_tree_style(),
            web_search_style: default_web_search_style(),
            show_day_separators: true,
            show_citations: true,
            citations_style: default_citations_style(),
            token_format: default_token_format(),
            skill_badge_style: default_skill_badge_style(),
            skill_badge_placement: default_skill_badge_placement(),
            task_list_style: default_task_list_style(),
            question_style: default_question_style(),
            restore_points_style: default_restore_points_style(),
            execution_flow_mode: default_execution_flow_mode(),
            chain_card_style: default_chain_card_style(),
            chain_border_style: default_chain_border_style(),
            chain_bg_fill: default_chain_bg_fill(),
            chain_connector_style: default_chain_connector_style(),
            show_intermediate_notes: true,
            chain_auto_expand_live: true,
            chain_default_open: true,
            divider_style: default_divider_style(),
            markdown_style: default_markdown_style(),
            notice_banner_style: default_notice_banner_style(),
            selection_toolbar_style: default_selection_toolbar_style(),
            rich_blocks_style: default_rich_blocks_style(),
            chat_style_preset: default_chat_style_preset(),
            welcome_layout: default_welcome_layout(),
            welcome_starter_style: default_welcome_starter_style(),
            welcome_show_glow: true,
            chat_header_style: default_chat_header_style(),
            chat_header_border: default_chat_header_border(),
            chat_header_bg: default_chat_header_bg(),
            turn_spacing: default_turn_spacing(),
            prose_density: default_prose_density(),
            show_user_label: true,
            assistant_surface_border: "none".into(),
            assistant_surface_bg: "transparent".into(),
            assistant_surface_radius: default_inherit_str(),
            user_bubble_border: default_inherit_str(),
            user_bubble_bg: "surface".into(),
            chain_radius_style: default_inherit_str(),
            chain_padding_style: default_turn_spacing(),
            chain_collapse_on_complete: true,
            split_cards_layout: default_split_cards_layout(),
            element_border_style: default_inherit_str(),
            element_bg_style: default_inherit_str(),
            code_wrap_lines: false,
            agent_flow_pillar: default_agent_flow_pillar(),
            mode_indicator_style: default_mode_indicator_style(),
            mode_float_menu_style: default_mode_float_menu_style(),
            mode_float_menu_position: default_mode_float_menu_position(),
            memory_badge_style: default_inherit_str(),
            memory_badge_placement: default_inherit_str(),
            timestamp_format: default_timestamp_format(),
            artifact_styles: BTreeMap::new(),
            component_chrome: default_signature_component_chrome(),
            chatcn_mode: default_chatcn_mode(),
            chatcn_message_layout: default_chatcn_message_layout(),
            chatcn_reasoning_variant: default_chatcn_reasoning_variant(),
            chatcn_reasoning_live_visibility: default_chatcn_reasoning_live_visibility(),
            chatcn_tool_variant: default_chatcn_tool_variant(),
            chatcn_tool_status_style: default_chatcn_tool_status_style(),
            chatcn_tool_status_show_duration: true,
            chatcn_thinking_variant: default_chatcn_thinking_variant(),
            chatcn_run_status_variant: default_chatcn_run_status_variant(),
            chatcn_markdown_density: default_chatcn_markdown_density(),
            chatcn_streaming_cadence: true,
            chatcn_streaming_caret: true,
            chatcn_composer_variant: default_chatcn_composer_variant(),
            chatcn_composer_width: default_chatcn_composer_width(),
            chatcn_send_button_shape: default_chatcn_send_button_shape(),
            chatcn_context_meter_variant: default_chatcn_context_meter_variant(),
            chatcn_empty_state_align: default_chatcn_empty_state_align(),
            chatcn_suggestions_variant: default_chatcn_suggestions_variant(),
            chatcn_show_avatars: true,
            chatcn_show_meta: true,
            chatcn_code_line_numbers: true,
            chatcn_code_wrap: false,
            chatcn_show_permission_mode: true,
            chatcn_show_zmode: true,
            chatcn_show_context_meter: true,
            chatcn_border_style: default_chatcn_border_style(),
            chatcn_corner_style: default_chatcn_corner_style(),
            chatcn_surface_bg: default_chatcn_surface_bg(),
            chatcn_composer_border: default_inherit_str(),
            chatcn_composer_corners: default_inherit_str(),
            chatcn_composer_bg: "transparent".into(),
            chatcn_specialized_tools: true,
            chatcn_trace_grouping: false,
            chatcn_trace_density: default_chatcn_trace_density(),
            chatcn_show_feedback: true,
            chatcn_feedback_mode: default_chatcn_feedback_mode(),
            chatcn_show_read_aloud: true,
            chatcn_show_cost_display: false,
            chatcn_cost_variant: default_chatcn_cost_variant(),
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
            chatcn_plan_placement: default_turn_artifact_placement(),
            chatcn_brainstorm_placement: default_turn_artifact_placement(),
            chatcn_changed_files_placement: default_turn_artifact_placement(),
            chatcn_clarification_trace_style: default_chatcn_clarification_trace_style(),
            chatcn_enable_prompt_cards: true,
            chatcn_prompt_card_variant: default_chatcn_prompt_card_variant(),
            chatcn_zcraft_card_variant: default_chatcn_zcraft_card_variant(),
            chatcn_zcraft_icon_style: default_chatcn_zcraft_icon_style(),
            chatcn_media_gen_enabled: true,
            chatcn_image_gen_enabled: true,
            chatcn_image_gen_variant: default_chatcn_image_gen_variant(),
            chatcn_image_gen_size: default_chatcn_media_gen_size(),
            chatcn_image_gen_badge_visibility: default_chatcn_media_badge_visibility(),
            chatcn_image_gen_interactive: true,
            chatcn_image_gen_show_prompt: true,
            chatcn_video_gen_enabled: true,
            chatcn_video_gen_variant: default_chatcn_video_gen_variant(),
            chatcn_video_player_style: default_chatcn_video_player_style(),
            chatcn_video_gen_size: default_chatcn_media_gen_size(),
            chatcn_video_gen_badge_visibility: default_chatcn_media_badge_visibility(),
            chatcn_video_gen_interactive: true,
            chatcn_video_gen_show_prompt: true,
            chatcn_media_gen_size: default_chatcn_media_gen_size(),
            chatcn_media_gen_interactive: true,
            chatcn_media_gen_show_prompt: true,
            chatcn_show_todo_list: true,
            todo_drawer_max_rows: default_todo_drawer_max_rows(),
            todo_drawer_auto_hide_done: true,
            composer_queue_style: default_composer_queue_style(),
            composer_drawer_auto_expand_blocking: true,
            composer_drawer_show_switcher: true,
            composer_drawer_switcher_style: default_composer_drawer_switcher_style(),
            composer_drawer_header_divider: false,
            composer_drawer_animation: default_composer_drawer_animation(),
            composer_drawer_button_shape: default_composer_drawer_button_shape(),
            composer_drawer_button_style: default_composer_drawer_button_style(),
            composer_drawer_button_size: default_composer_drawer_button_size(),
            chatcn_show_subagents: true,
            chatcn_show_commit_cards: true,
            chatcn_enable_math: true,
            chatcn_enable_mermaid: true,
            chatcn_enable_json_viewer: true,
            chatcn_enable_ansi: true,
            chatcn_file_card_variant: default_chatcn_file_card_variant(),
            chatcn_agent_card_variant: default_chatcn_agent_card_variant(),
            chatcn_rate_limit_variant: default_chatcn_rate_limit_variant(),
            agent_tree_rail_style: default_agent_tree_rail_style(),
            agent_tree_rail_animation: default_agent_tree_rail_animation(),
            agent_tree_show_icons: true,
            agent_tree_show_durations: true,
            agent_tree_density: default_agent_tree_density(),
            worked_for_style: default_worked_for_style(),
            worked_for_show_duration: true,
            worked_for_show_summary: false,
            worked_for_default_open: false,
            chatcn_show_attach_button: true,
            chatcn_show_model_picker: true,
            chatcn_thinking_show_loader: true,
            chatcn_thinking_loader_style: default_chatcn_thinking_loader_style(),
            chatcn_matrix_rounded: true,
            chatcn_thinking_loader_speed: default_chatcn_thinking_loader_speed(),
            chatcn_thinking_loader_dot_tone: default_chatcn_thinking_loader_dot_tone(),
            chatcn_thinking_loader_active_color: None,
            chatcn_thinking_loader_base_color: None,
            chatcn_run_status_show_icon: true,
            chatcn_run_status_show_timer: true,
            chatcn_run_status_show_loader: true,
            composer_menu_animation: default_composer_menu_animation(),
            composer_menu_density: default_composer_menu_density(),
            chatcn_mode_switcher_variant: default_chatcn_mode_switcher_variant(),
            chatcn_inline_code_variant: default_chatcn_inline_code_variant(),
            chatcn_table_variant: default_chatcn_table_variant(),
            chatcn_snippet_variant: default_chatcn_snippet_variant(),
            chatcn_changed_files_variant: default_chatcn_changed_files_variant(),
            chatcn_test_results_variant: default_chatcn_test_results_variant(),
            chatcn_stack_trace_variant: default_chatcn_stack_trace_variant(),
            chatcn_plan_variant: default_chatcn_plan_variant(),
            chatcn_task_variant: default_chatcn_task_variant(),
            chatcn_checkpoint_variant: default_chatcn_checkpoint_variant(),
            chatcn_commit_variant: default_chatcn_commit_variant(),
            chatcn_questionnaire_variant: default_chatcn_questionnaire_variant(),
            chatcn_research_variant: default_chatcn_research_variant(),
            chatcn_retrieved_chunks_variant: default_chatcn_retrieved_chunks_variant(),
            chatcn_follow_ups_variant: default_chatcn_follow_ups_variant(),
            chatcn_confirmation_variant: default_chatcn_confirmation_variant(),
            chatcn_background_run_variant: default_chatcn_background_run_variant(),
            chatcn_generation_stats_variant: default_chatcn_generation_stats_variant(),
            ai_elements_artifact_variant: default_ai_elements_artifact_variant(),
            ai_elements_file_tree_variant: default_ai_elements_file_tree_variant(),
            ai_elements_inspector_variant: default_ai_elements_inspector_variant(),
            show_assistant_header: true,
            show_header_timestamp: false,
            turn_meta_model_position: default_turn_meta_model_position(),
            turn_meta_show_tokens: true,
            turn_meta_show_cached: false,
            turn_meta_show_cost: false,
            turn_meta_show_duration: false,
            turn_meta_show_timestamp: true,
            show_agent_avatar: true,
            show_user_avatar: true,
            chatcn_trace_variant: default_chatcn_trace_variant(),
            uistacks_connectors_variant: default_uistacks_connectors_variant(),
            chatcn_show_connectors_strip: false,
            uistacks_review_stack_variant: default_uistacks_review_stack_variant(),
            uistacks_redacted_mode: default_uistacks_redacted_mode(),
            uistacks_chat_search_variant: default_uistacks_chat_search_variant(),
            chatcn_show_chat_search: false,
            uistacks_prompt_attachments_style: default_uistacks_prompt_attachments_style(),
            uistacks_mention_prompt_style: default_uistacks_mention_prompt_style(),
            agent_message_layout: default_agent_message_layout(),
            context_meter_menu_style: default_context_meter_menu_style(),
            composer_loader_style: default_composer_loader_style(),
            thinking_orb_state: default_thinking_orb_state(),
            send_button_effect: default_send_button_effect(),
            inline_chip_style: default_inline_chip_style(),
            agent_tree_rail_color_tone: default_agent_tree_rail_color_tone(),
            agent_tree_rail_color: None,
            chatcn_tool_bash_variant: default_chatcn_tool_bash_variant(),
            chatcn_tool_web_search_variant: default_chatcn_tool_web_search_variant(),
            chatcn_memory_chip_variant: default_chatcn_memory_chip_variant(),
            chatcn_error_state_variant: default_chatcn_error_state_variant(),
            composer_loader_color_tone: default_composer_loader_color_tone(),
            composer_loader_color_primary: None,
            composer_loader_color_secondary: None,
            composer_loader_speed: default_composer_loader_speed(),
            composer_loader_strength: default_composer_loader_strength(),
            show_skill_badges: true,
            show_graph_badges: true,
            show_vault_badges: true,
            chatcn_show_changed_files: true,
            chatcn_show_brainstorm_cards: true,
            chatcn_show_orchestrator_strip: false,
            link_hover_style: default_link_hover_style(),
            chat_checkbox_style: default_checkbox_style(),
            chat_scrollbar_style: default_chat_scrollbar_style(),
            chat_scrollbar_side: default_chat_scrollbar_side(),
            chat_scrollbar_width_px: default_chat_scrollbar_width_px(),
            chat_scroll_indicator: default_chat_scroll_indicator(),
            chat_tooltip_style: default_chat_tooltip_style(),
            chat_tooltip_shape: default_tooltip_shape(),
            chat_tooltip_motion: default_tooltip_motion(),
            chat_show_hover_hints: true,
            chat_popover_style: default_popover_style(),
            vertical_stream_style: default_vertical_stream_style(),
            activity_badges_position: default_activity_badges_position(),
            show_workflow_badges: true,
            chatcn_trace_group_variant: default_chatcn_trace_group_variant(),
            chatcn_system_notice_variant: default_chatcn_system_notice_variant(),
            chatcn_safety_notice_variant: default_chatcn_safety_notice_variant(),
            chatcn_agent_notification_variant: default_chatcn_agent_notification_variant(),
            composer_cursor_style: default_composer_cursor_style(),
            composer_cursor_speed: default_composer_cursor_speed(),
            composer_input_animation: default_composer_input_animation(),
            composer_focus_style: default_composer_focus_style(),
            composer_focus_color: default_composer_focus_color(),
            composer_focus_custom_color: default_composer_focus_custom_color(),
            composer_focus_secondary_color: None,
            composer_focus_speed: default_composer_focus_speed(),
            composer_focus_gradient: true,
            composer_focus_glow: true,
            composer_focus_width_px: default_composer_focus_width_px(),
            composer_focus_intensity: default_composer_focus_intensity(),
            composer_loader_gradient: true,
            composer_loader_glow: true,
            chatcn_sources_variant: default_chatcn_sources_variant(),
            composer_backdrop_style: default_composer_backdrop_style(),
            composer_backdrop_blur_px: default_composer_backdrop_blur_px(),
            composer_backdrop_shadow: true,
            composer_backdrop_shadow_density: default_composer_backdrop_shadow_density(),
            composer_backdrop_top_height_px: default_composer_backdrop_top_height_px(),
            chat_page_max_width_px: default_chat_page_max_width_px(),
            chatcn_streaming_caret_style: default_chatcn_streaming_caret_style(),
            chatcn_read_aloud_variant: default_chatcn_read_aloud_variant(),
            prompt_attach_variant: default_prompt_attach_variant(),
            prompt_permission_variant: default_prompt_permission_variant(),
            chatcn_math_variant: default_chatcn_math_variant(),
            chatcn_mermaid_variant: default_chatcn_mermaid_variant(),
            chatcn_json_viewer_variant: default_chatcn_json_viewer_variant(),
            chatcn_ansi_output_variant: default_chatcn_ansi_output_variant(),
            chatcn_subagent_variant: default_chatcn_subagent_variant(),
            chatcn_handoff_variant: default_chatcn_handoff_variant(),
            chatcn_reasoning_stream_style: default_chatcn_reasoning_stream_style(),
            chatcn_tool_code_exec_variant: default_chatcn_tool_code_exec_variant(),
            chatcn_tool_file_read_variant: default_chatcn_tool_file_read_variant(),
            chatcn_tool_search_code_variant: default_chatcn_tool_search_code_variant(),
            chatcn_tool_browser_variant: default_chatcn_tool_browser_variant(),
            chatcn_tool_fallback_variant: default_chatcn_tool_fallback_variant(),
            worked_for_thoughts_style: "minimal".into(),
            worked_for_activity_style: default_worked_for_group_style(),
            composer_attachments_variant: default_composer_attachments_variant(),
            composer_attachments_show_size: true,
            composer_autocomplete_enabled: true,
            composer_autocomplete_style: default_composer_autocomplete_style(),
            composer_autocomplete_opacity: default_composer_autocomplete_opacity(),
            composer_autocomplete_hint: default_composer_autocomplete_hint(),
            chatcn_show_voice_mic: true,
            prompt_voice_mic_variant: default_prompt_voice_mic_variant(),
            prompt_voice_mic_animation: default_prompt_voice_mic_animation(),
            prompt_voice_mic_idle_icon: default_prompt_voice_mic_idle_icon(),
            prompt_voice_mic_active_icon: default_prompt_voice_mic_active_icon(),
            prompt_voice_flow_style: default_prompt_voice_flow_style(),
            prompt_voice_mode_toggle: false,
            agent_phase_vocabulary: default_agent_phase_vocabulary(),
            agent_phase_custom_words: BTreeMap::new(),
            worked_for_label_preset: default_worked_for_label_preset(),
            worked_for_custom_label: None,
            agent_activity_label_preset: default_agent_activity_label_preset(),
            agent_activity_custom_label: None,
            scroll_to_bottom_style: default_scroll_to_bottom_style(),
            scroll_to_bottom_icon: default_scroll_to_bottom_icon(),
            scroll_to_bottom_position: default_scroll_to_bottom_position(),
            empty_greeting_mode: default_empty_greeting_mode(),
            empty_greeting_show_name: false,
            empty_greeting_name: None,
            empty_greeting_title: None,
            empty_greeting_subtitle: None,
            starter_suggestions_mode: default_starter_suggestions_mode(),
            prompt_attach_icon: default_prompt_attach_icon(),
            chatcn_send_button_icon: default_chatcn_send_button_icon(),
            background_skin: default_chat_background_skin(),
            background_image_url: None,
            background_opacity: default_chat_background_opacity(),
            background_blur_px: 0,
            background_scrim: default_chat_background_scrim(),
            background_motion_speed: default_chat_background_motion_speed(),
            empty_subtitle_variant: default_empty_subtitle_variant(),
            empty_greeting_animation: default_empty_greeting_animation(),
            empty_greeting_allow_agent: true,
            fabrickit_more_trigger_style: default_fabrickit_more_trigger_style(),
            fabrickit_more_menu_style: default_fabrickit_more_menu_style(),
            prompt_attach_menu_style: default_prompt_attach_menu_style(),
            prompt_attach_menu_show_uploads: true,
            prompt_attach_menu_show_workspace: true,
            prompt_attach_menu_show_context: true,
        }
    }
}

fn default_signature_component_chrome() -> BTreeMap<String, SurfaceChromeOverride> {
    let mut map = BTreeMap::new();
    let borderless_glass = || SurfaceChromeOverride {
        border: "none".into(),
        border_width_px: Some(0.0),
        radius: "inherit".into(),
        bg: "glass".into(),
        bg_opacity: Some(72),
        ..Default::default()
    };
    let borderless_transparent = || SurfaceChromeOverride {
        border: "none".into(),
        border_width_px: Some(0.0),
        radius: "inherit".into(),
        bg: "transparent".into(),
        bg_opacity: Some(0),
        ..Default::default()
    };
    let borderless_inherit = || SurfaceChromeOverride {
        border: "none".into(),
        border_width_px: Some(0.0),
        radius: "inherit".into(),
        bg: "inherit".into(),
        ..Default::default()
    };

    for key in [
        "ai_elements_file_tree",
        "approval",
        "chatcn_background_run",
        "chatcn_changed_files",
        "chatcn_commit_card",
        "chatcn_file_card",
        "chatcn_json_viewer",
        "chatcn_memory_chip",
        "chatcn_mermaid",
        "chatcn_plan",
        "chatcn_prompt_card",
        "chatcn_snippet",
        "chatcn_stack_trace",
        "chatcn_test_results",
        "chatcn_tool_web_search",
        "citations",
        "file_diff",
        "prompt_fabrickit_more_menu",
        "prompt_model_picker",
        "todo_list",
        "tool_status",
    ] {
        map.insert(key.into(), borderless_glass());
    }
    for key in [
        "agent_work",
        "chatcn_questionnaire",
        "context_meter",
        "prompt_voice_mic",
        "reasoning_stream",
        "sources",
    ] {
        map.insert(key.into(), borderless_transparent());
    }
    for key in [
        "ai_elements_artifact",
        "chatcn_ansi_output",
        "chatcn_confirmation_card",
        "chatcn_error_state",
        "chatcn_media_generation",
        "chatcn_read_aloud",
        "chatcn_reasoning_effort",
        "chatcn_suggestions",
        "code_block",
        "composer_drawer",
        "hover_hints",
        "inline_chip",
        "prompt_attach",
        "prompt_fabrickit_more_trigger",
        "prompt_input",
        "reasoning",
        "scroller",
        "sidebar_frame",
        "tool_call",
        "uistacks_connectors_strip",
        "worked_for_activity",
    ] {
        map.insert(key.into(), borderless_inherit());
    }

    map.insert(
        "prompt_attach_menu".into(),
        SurfaceChromeOverride {
            border: "none".into(),
            border_width_px: Some(0.0),
            radius: "inherit".into(),
            bg: "canvas".into(),
            bg_opacity: Some(100),
            ..Default::default()
        },
    );
    map.insert(
        "send_button".into(),
        SurfaceChromeOverride {
            border: "none".into(),
            border_width_px: Some(0.0),
            radius: "inherit".into(),
            radius_px: Some(8),
            bg: "glass".into(),
            bg_opacity: Some(72),
            ..Default::default()
        },
    );
    map.insert(
        "prompt_zmode".into(),
        SurfaceChromeOverride {
            border: "none".into(),
            border_width_px: Some(0.0),
            radius: "inherit".into(),
            radius_px: Some(16),
            bg: "glass".into(),
            bg_opacity: Some(72),
            ..Default::default()
        },
    );
    map.insert(
        "prompt_model_menu".into(),
        SurfaceChromeOverride {
            border: "none".into(),
            border_width_px: Some(0.0),
            radius: "inherit".into(),
            bg: "card".into(),
            bg_color: Some("var(--bg)".into()),
            bg_opacity: Some(100),
            ..Default::default()
        },
    );
    map.insert(
        "context_meter_menu".into(),
        SurfaceChromeOverride {
            border: "none".into(),
            border_width_px: Some(0.0),
            radius: "inherit".into(),
            bg: "card".into(),
            bg_color: Some("var(--bg)".into()),
            bg_opacity: Some(100),
            ..Default::default()
        },
    );
    map.insert(
        "prompt_permission_menu".into(),
        SurfaceChromeOverride {
            border: "none".into(),
            border_width_px: Some(0.0),
            radius: "inherit".into(),
            bg: "card".into(),
            bg_color: Some("var(--bg)".into()),
            ..Default::default()
        },
    );
    map.insert(
        "prompt_zmode_menu".into(),
        SurfaceChromeOverride {
            border: "none".into(),
            border_width_px: Some(0.0),
            radius: "inherit".into(),
            bg: "glass".into(),
            bg_color: Some("var(--bg)".into()),
            bg_opacity: Some(72),
            ..Default::default()
        },
    );
    map.insert(
        "chatcn_table".into(),
        SurfaceChromeOverride {
            border: "none".into(),
            border_width_px: Some(0.0),
            radius: "inherit".into(),
            bg: "surface".into(),
            bg_opacity: Some(100),
            ..Default::default()
        },
    );
    map.insert(
        "dock_shell".into(),
        SurfaceChromeOverride {
            border: "inherit".into(),
            radius: "inherit".into(),
            bg: "glass".into(),
            bg_opacity: Some(72),
            ..Default::default()
        },
    );
    map
}

fn default_chatcn_mode() -> String { "interleaved".into() }
fn default_chat_scrollbar_style() -> String { "accent_thin".into() }
fn default_chat_scrollbar_width_px() -> u8 { 3 }
fn default_chat_scroll_indicator() -> String { "heroui_scroll_shadow".into() }
fn default_chat_tooltip_style() -> String { "accent_edge".into() }
fn default_vertical_stream_style() -> String { "transitions_reasoning".into() }
fn default_chatcn_reasoning_stream_style() -> String { "beui_agent_activity".into() }
fn default_chatcn_tool_code_exec_variant() -> String { "chatcn".into() }
fn default_chatcn_tool_file_read_variant() -> String { "code_gutter".into() }
fn default_chatcn_tool_search_code_variant() -> String { "grouped_matches".into() }
fn default_chatcn_tool_browser_variant() -> String { "timeline_viewport".into() }
fn default_chatcn_tool_fallback_variant() -> String { "structured_fields".into() }
fn default_worked_for_group_style() -> String { "card".into() }
fn default_activity_badges_position() -> String { "under_header".into() }
fn default_chatcn_trace_group_variant() -> String { "chatcn".into() }
fn default_chatcn_system_notice_variant() -> String { "chatcn".into() }
fn default_chatcn_safety_notice_variant() -> String { "beui_alert".into() }
fn default_chatcn_agent_notification_variant() -> String { "beui_animated_toast_stack".into() }
fn default_composer_cursor_style() -> String { "skiper106_smooth".into() }
fn default_composer_cursor_speed() -> String { "smooth".into() }
fn default_composer_input_animation() -> String { "skiper106_focus".into() }
fn default_composer_focus_style() -> String { "libraries_border_beam".into() }
fn default_composer_focus_color() -> String { "custom".into() }
fn default_composer_focus_custom_color() -> Option<String> { Some("#ea5829".into()) }
fn default_composer_focus_speed() -> String { "normal".into() }
fn default_composer_focus_width_px() -> f32 { 1.0 }
fn default_composer_focus_intensity() -> String { "balanced".into() }
fn default_chatcn_sources_variant() -> String { "chatcn_source_document".into() }
fn default_composer_backdrop_style() -> String { "soft_blur_shadow".into() }
fn default_composer_backdrop_blur_px() -> u8 { 6 }
fn default_composer_backdrop_shadow_density() -> u8 { 100 }
fn default_composer_backdrop_top_height_px() -> u8 { 22 }
fn default_agent_phase_vocabulary() -> String { "zenko_default".into() }
fn default_todo_drawer_max_rows() -> u8 { 4 }
fn default_composer_queue_style() -> String { "drawer_mono_stack".into() }
fn default_composer_drawer_switcher_style() -> String { "minimal_text".into() }
fn default_composer_drawer_animation() -> String { "inherit".into() }
fn default_composer_drawer_button_shape() -> String { "pill".into() }
fn default_composer_drawer_button_style() -> String { "ghost".into() }
fn default_composer_drawer_button_size() -> String { "balanced".into() }
fn default_chat_page_max_width_px() -> u16 { 960 }
fn default_chatcn_streaming_caret_style() -> String { "vertical_beam".into() }
fn default_chatcn_read_aloud_variant() -> String { "icon_button".into() }
fn default_prompt_attach_variant() -> String { "ghost_icon".into() }
fn default_prompt_permission_variant() -> String { "chatcn_dropdown".into() }
fn default_chatcn_math_variant() -> String { "clean_block".into() }
fn default_chatcn_mermaid_variant() -> String { "card_toolbar".into() }
fn default_chatcn_json_viewer_variant() -> String { "borderless_tree".into() }
fn default_chatcn_ansi_output_variant() -> String { "terminal_card".into() }
fn default_chatcn_subagent_variant() -> String { "drawer_worker_rows".into() }
fn default_chatcn_handoff_variant() -> String { "card_banner".into() }
fn default_chatcn_message_layout() -> String { "auto".into() }
fn default_chatcn_reasoning_variant() -> String { "inline".into() }
fn default_chatcn_reasoning_live_visibility() -> String { "auto_collapse".into() }
fn default_chatcn_tool_variant() -> String { "inline_aui_merged".into() }
fn default_chatcn_tool_status_style() -> String { "duration_check".into() }
fn default_chatcn_thinking_variant() -> String { "label".into() }
fn default_chatcn_run_status_variant() -> String { "beui_reasoning_cascade".into() }
fn default_chatcn_markdown_density() -> String { "default".into() }
fn default_chatcn_composer_variant() -> String { "fabrickit_textarea".into() }
fn default_chatcn_composer_width() -> String { "compact".into() }
fn default_chatcn_send_button_shape() -> String { "round".into() }
fn default_chatcn_context_meter_variant() -> String { "beui_meter".into() }
fn default_chatcn_empty_state_align() -> String { "center".into() }
fn default_chatcn_suggestions_variant() -> String { "chips".into() }
fn default_chatcn_border_style() -> String { "none".into() }
fn default_chatcn_corner_style() -> String { "inherit".into() }
fn default_chatcn_surface_bg() -> String { "default".into() }
fn default_chatcn_trace_density() -> String { "default".into() }
fn default_chatcn_feedback_mode() -> String { "chips".into() }
fn default_chatcn_cost_variant() -> String { "message".into() }
fn default_chatcn_file_card_variant() -> String { "default".into() }
fn default_chatcn_agent_card_variant() -> String { "card".into() }
fn default_chatcn_rate_limit_variant() -> String { "beui_alert".into() }
fn default_agent_tree_rail_style() -> String { "curved".into() }
fn default_agent_tree_rail_animation() -> String { "none".into() }
fn default_chat_scrollbar_side() -> String { "right".into() }
fn default_agent_tree_density() -> String { "balanced".into() }
fn default_worked_for_style() -> String { "minimal".into() }
fn default_chatcn_thinking_loader_style() -> String { "rareui_animated_icon".into() }
fn default_chatcn_thinking_loader_speed() -> String { "normal".into() }
fn default_chatcn_thinking_loader_dot_tone() -> String { "theme_accent".into() }
fn default_composer_menu_animation() -> String { "blur_rise".into() }
fn default_composer_menu_density() -> String { "compact".into() }
fn default_chatcn_mode_switcher_variant() -> String { "menu_chips".into() }
fn default_chatcn_inline_code_variant() -> String { "accent_solid".into() }
fn default_chatcn_table_variant() -> String { "aui_data_table".into() }
fn default_chatcn_snippet_variant() -> String { "aimran_copy_command".into() }
fn default_chatcn_changed_files_variant() -> String { "aui_file_tree".into() }
fn default_chatcn_test_results_variant() -> String { "chatcn".into() }
fn default_chatcn_stack_trace_variant() -> String { "card".into() }
fn default_chatcn_plan_variant() -> String { "ai_elements_plan".into() }
fn default_turn_artifact_placement() -> String { "agent_activity".into() }
fn default_chatcn_clarification_trace_style() -> String { "qa_compact".into() }
fn default_chatcn_prompt_card_variant() -> String { "chatgpt_canvas".into() }
fn default_chatcn_zcraft_card_variant() -> String { "soft_pill".into() }
fn default_chatcn_zcraft_icon_style() -> String { "monochrome".into() }
fn default_chatcn_image_gen_variant() -> String { "beui_dither".into() }
fn default_chatcn_video_gen_variant() -> String { "beui_cinema_dither".into() }
fn default_chatcn_video_player_style() -> String { "minimal_bar".into() }
fn default_chatcn_media_gen_size() -> String { "balanced".into() }
fn default_chatcn_media_badge_visibility() -> String { "hover_only".into() }
fn default_chatcn_task_variant() -> String { "ai_elements_task".into() }
fn default_chatcn_checkpoint_variant() -> String { "ai_elements_checkpoint".into() }
fn default_chatcn_commit_variant() -> String { "chatcn".into() }
fn default_chatcn_questionnaire_variant() -> String { "drawer_option_list".into() }
fn default_chatcn_research_variant() -> String { "ai_elements_cot".into() }
fn default_chatcn_retrieved_chunks_variant() -> String { "score".into() }
fn default_chatcn_follow_ups_variant() -> String { "list".into() }
fn default_chatcn_confirmation_variant() -> String { "ai_elements_confirmation".into() }
fn default_chatcn_background_run_variant() -> String { "card".into() }
fn default_chatcn_generation_stats_variant() -> String { "panel".into() }
fn default_ai_elements_artifact_variant() -> String { "card".into() }
fn default_ai_elements_file_tree_variant() -> String { "beui_file_tree".into() }
fn default_ai_elements_inspector_variant() -> String { "schema".into() }
fn default_turn_meta_model_position() -> String { "top".into() }
fn default_chatcn_trace_variant() -> String { "chatcn".into() }
fn default_uistacks_connectors_variant() -> String { "uistacks_strip".into() }
fn default_uistacks_review_stack_variant() -> String { "stacked".into() }
fn default_uistacks_redacted_mode() -> String { "pill".into() }
fn default_uistacks_chat_search_variant() -> String { "floating".into() }
fn default_uistacks_prompt_attachments_style() -> String { "strip".into() }
fn default_uistacks_mention_prompt_style() -> String { "pills".into() }
fn default_agent_message_layout() -> String { "flat".into() }
fn default_context_meter_menu_style() -> String { "kokonut_dithered".into() }
fn default_composer_loader_style() -> String { "libraries_border_beam".into() }
fn default_thinking_orb_state() -> String { "working".into() }
fn default_send_button_effect() -> String { "default".into() }
fn default_inline_chip_style() -> String { "chatcn".into() }
fn default_agent_tree_rail_color_tone() -> String { "custom".into() }
fn default_chatcn_tool_bash_variant() -> String { "chatcn".into() }
fn default_chatcn_tool_web_search_variant() -> String { "chatcn".into() }
fn default_chatcn_memory_chip_variant() -> String { "minimal_outline".into() }
fn default_chatcn_error_state_variant() -> String { "drawer_minimal_strip".into() }
fn default_composer_loader_color_tone() -> String { "iridescent".into() }
fn default_composer_loader_speed() -> String { "normal".into() }
fn default_composer_loader_strength() -> f32 { 0.75 }

fn default_chat_style_preset() -> String { "split_workbench".into() }
fn default_welcome_layout() -> String { "top_hero".into() }
fn default_welcome_starter_style() -> String { "hairline_cards".into() }
fn default_chat_header_style() -> String { "hidden".into() }
fn default_chat_header_border() -> String { "hairline".into() }
fn default_chat_header_bg() -> String { "transparent".into() }
fn default_turn_spacing() -> String { "balanced".into() }
fn default_prose_density() -> String { "comfortable".into() }
fn default_split_cards_layout() -> String { "stacked".into() }
fn default_agent_flow_pillar() -> String { "parallel_cards".into() }
fn default_mode_indicator_style() -> String { "top_hairline".into() }
fn default_mode_float_menu_style() -> String { "drawer_plan_bar".into() }
fn default_mode_float_menu_position() -> String { "top_center".into() }
fn default_timestamp_format() -> String { "time_12h".into() }

fn default_chat_background() -> String { "clean".into() }
fn default_content_width() -> String { "narrow".into() }
fn default_user_bubble() -> String { "easeui_bubble".into() }
fn default_model_badge_style() -> String { "minimal_text".into() }
fn default_citations_style() -> String { "uistacks_citation".into() }
fn default_thinking_style() -> String { "collapsible_steps".into() }
fn default_tool_card_style() -> String { "aui_tool_call_icon".into() }
fn default_scroller_style() -> String { "chatcn_scroll".into() }
fn default_streaming_style() -> String { "aui_streaming_text".into() }
fn default_emphasis_style() -> String { "accent".into() }
fn default_heading_style() -> String { "accent_underline".into() }
fn default_approval_style() -> String { "drawer_hold_confirm".into() }
fn default_activity_style() -> String { "aui_tool_call_icon".into() }
fn default_loader_variant() -> String { "dot-matrix".into() }
fn default_loading_style() -> String { "beui_loader".into() }
fn default_message_actions_style() -> String { "beui_inline".into() }
fn default_diff_style() -> String { "chatcn_diff".into() }
fn default_shell_style() -> String { "aui_terminal_block".into() }
fn default_code_block_style() -> String { "chatcn_code_block".into() }
fn default_error_state_style() -> String { "aui_error_card".into() }
fn default_stopped_run_style() -> String { "aui_stopped_run".into() }
fn default_file_tree_style() -> String { "minimal_flat".into() }
fn default_web_search_style() -> String { "minimal_links".into() }
fn default_token_format() -> String { "compact_decimal".into() }
fn default_skill_badge_style() -> String { "segmented_tag".into() }
fn default_skill_badge_placement() -> String { "header_inline".into() }
fn default_task_list_style() -> String { "minimal_rings".into() }
fn default_question_style() -> String { "aui_question_flow".into() }
fn default_restore_points_style() -> String { "uistacks_restore_points".into() }
fn default_agent_avatar_frame() -> String { "bare".into() }
fn default_user_avatar() -> String { "hidden".into() }
fn default_user_avatar_frame() -> String { "bare".into() }
fn default_execution_flow_mode() -> String { "split_two_cards".into() }
fn default_chain_card_style() -> String { "glass_surface".into() }
fn default_chain_border_style() -> String { "hairline".into() }
fn default_chain_bg_fill() -> String { "card_solid".into() }
fn default_chain_connector_style() -> String { "step_nodes".into() }
fn default_divider_style() -> String { "classic_line".into() }
fn default_markdown_style() -> String { "editorial_warm".into() }
fn default_notice_banner_style() -> String { "chatcn_banners".into() }
fn default_selection_toolbar_style() -> String { "chatcn_floating".into() }
fn default_rich_blocks_style() -> String { "compact_cards".into() }
fn default_composer_attachments_variant() -> String { "aui_composer_attachments".into() }
fn default_composer_autocomplete_style() -> String { "muted_ghost".into() }
fn default_composer_autocomplete_opacity() -> u8 { 48 }
fn default_composer_autocomplete_hint() -> String { "tab_pill".into() }
fn default_prompt_voice_mic_variant() -> String { "morph_voice_pill".into() }
fn default_prompt_voice_mic_animation() -> String { "eq_bars".into() }
fn default_prompt_voice_mic_idle_icon() -> String { "mic".into() }
fn default_prompt_voice_mic_active_icon() -> String { "rotating_square".into() }
fn default_prompt_voice_flow_style() -> String { "minimal_strip".into() }
fn default_worked_for_label_preset() -> String { "worked_for".into() }
fn default_agent_activity_label_preset() -> String { "agent_activity".into() }
fn default_scroll_to_bottom_style() -> String { "floating_circle".into() }
fn default_scroll_to_bottom_icon() -> String { "chevron_down".into() }
fn default_scroll_to_bottom_position() -> String { "center".into() }
fn default_empty_greeting_mode() -> String { "time_of_day".into() }
fn default_empty_subtitle_variant() -> String { "classic".into() }
fn default_empty_greeting_animation() -> String { "none".into() }
fn default_fabrickit_more_trigger_style() -> String { "corner_dots".into() }
fn default_fabrickit_more_menu_style() -> String { "clean_stack".into() }
fn default_prompt_attach_menu_style() -> String { "minimal_icons".into() }
fn default_chat_background_skin() -> String { "none".into() }
fn default_chat_background_opacity() -> u8 { 55 }
fn default_chat_background_scrim() -> u8 { 45 }
fn default_chat_background_motion_speed() -> String { "slow".into() }
fn default_starter_suggestions_mode() -> String { "smart_resume".into() }
fn default_prompt_attach_icon() -> String { "paperclip".into() }
fn default_chatcn_send_button_icon() -> String { "arrow_up".into() }

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DashboardSlotConfig {
    #[serde(default = "default_dashboard_layout")]
    pub layout: String,
    #[serde(default = "default_dashboard_widget_kit")]
    pub widget_kit: String,
    #[serde(default = "default_dashboard_recap_style")]
    pub recap_style: String,
    #[serde(default = "default_dashboard_chart_theme")]
    pub chart_theme: String,
    #[serde(default = "default_dashboard_heatmap_shape")]
    pub heatmap_shape: String,
    #[serde(default = "default_dashboard_heatmap_range")]
    pub heatmap_range: String,
    #[serde(default = "default_true_ui")]
    pub show_recap_card: bool,
    #[serde(default = "default_true_ui")]
    pub show_quota_gauges: bool,
    #[serde(default = "default_true_ui")]
    pub show_heatmap: bool,
    #[serde(default = "default_true_ui")]
    pub show_storage_vault: bool,
    #[serde(default = "default_true_ui")]
    pub show_api_keys: bool,
    #[serde(default = "default_true_ui")]
    pub show_usage_meter: bool,
    #[serde(default = "default_true_ui")]
    pub show_token_trends: bool,
    #[serde(default = "default_true_ui")]
    pub show_tools_table: bool,
    #[serde(default)]
    pub show_subagents_jobs: bool,
    #[serde(default)]
    pub show_logs: bool,
    #[serde(default)]
    pub show_faq: bool,
}

impl Default for DashboardSlotConfig {
    fn default() -> Self {
        Self {
            layout: default_dashboard_layout(),
            widget_kit: default_dashboard_widget_kit(),
            recap_style: default_dashboard_recap_style(),
            chart_theme: default_dashboard_chart_theme(),
            heatmap_shape: default_dashboard_heatmap_shape(),
            heatmap_range: default_dashboard_heatmap_range(),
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
        }
    }
}

fn default_dashboard_layout() -> String { "bento_grid".into() }
fn default_dashboard_widget_kit() -> String { "echarts".into() }
fn default_dashboard_recap_style() -> String { "motion_brew_recap".into() }
fn default_dashboard_chart_theme() -> String { "monochrome_accent".into() }
fn default_dashboard_heatmap_shape() -> String { "square".into() }
fn default_dashboard_heatmap_range() -> String { "year".into() }

/// ZBrowser appearance, Border Beam / Aura, Bibata AI Cursor, and Floating Menu customization
/// exposed inside Theme Studio (`AppearanceStudio`) and kept in sync with `[browser].overlay`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrowserSlotConfig {
    #[serde(default = "default_browser_chrome_style")]
    pub chrome_style: String,
    #[serde(default = "default_browser_window_controls")]
    pub window_controls: String,
    #[serde(default = "default_true_ui")]
    pub beam_enabled: bool,
    #[serde(default = "default_browser_beam_style")]
    pub beam_style: String,
    #[serde(default = "default_browser_beam_color")]
    pub beam_color_variant: String,
    #[serde(default = "default_browser_beam_strength")]
    pub beam_strength: f32,
    #[serde(default = "default_true_ui")]
    pub cursor_enabled: bool,
    #[serde(default = "default_browser_cursor_style")]
    pub cursor_style: String,
    #[serde(default = "default_browser_cursor_size")]
    pub cursor_size_px: u16,
    #[serde(default = "default_true_ui")]
    pub floating_menu_enabled: bool,
    #[serde(default = "default_browser_menu_position")]
    pub floating_menu_position: String,
    #[serde(default = "default_true_ui")]
    pub page_agent_hud: bool,
}

impl Default for BrowserSlotConfig {
    fn default() -> Self {
        Self {
            chrome_style: default_browser_chrome_style(),
            window_controls: default_browser_window_controls(),
            beam_enabled: true,
            beam_style: default_browser_beam_style(),
            beam_color_variant: default_browser_beam_color(),
            beam_strength: default_browser_beam_strength(),
            cursor_enabled: true,
            cursor_style: default_browser_cursor_style(),
            cursor_size_px: default_browser_cursor_size(),
            floating_menu_enabled: true,
            floating_menu_position: default_browser_menu_position(),
            page_agent_hud: true,
        }
    }
}

impl BrowserSlotConfig {
    pub fn to_overlay_config(&self) -> crate::config::BrowserOverlayConfig {
        crate::config::BrowserOverlayConfig {
            chrome_style: self.chrome_style.clone(),
            window_controls: self.window_controls.clone(),
            beam_enabled: self.beam_enabled,
            beam_style: self.beam_style.clone(),
            beam_color_variant: self.beam_color_variant.clone(),
            beam_strength: self.beam_strength.clamp(0.0, 1.0),
            cursor_enabled: self.cursor_enabled,
            cursor_style: self.cursor_style.clone(),
            cursor_size_px: self.cursor_size_px.clamp(
                crate::ZBROWSER_MIN_CURSOR_SIZE_PX,
                crate::ZBROWSER_MAX_CURSOR_SIZE_PX,
            ),
            floating_menu_enabled: self.floating_menu_enabled,
            floating_menu_position: self.floating_menu_position.clone(),
            page_agent_hud: self.page_agent_hud,
        }
    }

    pub fn from_overlay_config(ov: &crate::config::BrowserOverlayConfig) -> Self {
        Self {
            chrome_style: ov.chrome_style.clone(),
            window_controls: ov.window_controls.clone(),
            beam_enabled: ov.beam_enabled,
            beam_style: ov.beam_style.clone(),
            beam_color_variant: ov.beam_color_variant.clone(),
            beam_strength: ov.beam_strength.clamp(0.0, 1.0),
            cursor_enabled: ov.cursor_enabled,
            cursor_style: ov.cursor_style.clone(),
            cursor_size_px: ov.cursor_size_px.clamp(
                crate::ZBROWSER_MIN_CURSOR_SIZE_PX,
                crate::ZBROWSER_MAX_CURSOR_SIZE_PX,
            ),
            floating_menu_enabled: ov.floating_menu_enabled,
            floating_menu_position: ov.floating_menu_position.clone(),
            page_agent_hud: ov.page_agent_hud,
        }
    }
}

/// Extension trait bridging Zenko's `UiCustomization` into `zenko_browser_core::BrowserThemeColors`
/// without coupling `zenko-browser-core` to Zenko's WebUI theme types.
pub trait BrowserThemeFromUi {
    fn from_ui(ui: &UiCustomization) -> crate::BrowserThemeColors;
}

impl BrowserThemeFromUi for crate::BrowserThemeColors {
    fn from_ui(ui: &UiCustomization) -> crate::BrowserThemeColors {
        crate::BrowserThemeColors {
            bg: ui.colors.background.clone(),
            surface: ui.colors.surface.clone(),
            border: ui.colors.border.clone(),
            text: ui.colors.foreground.clone(),
            muted: ui.colors.muted.clone(),
            accent: ui.colors.accent.clone(),
            mode: ui.mode.as_str().to_string(),
            chrome_style: ui.components.browser.chrome_style.clone(),
            window_controls: ui.components.browser.window_controls.clone(),
        }
    }
}

fn default_browser_chrome_style() -> String { crate::ZBROWSER_DEFAULT_CHROME_STYLE.into() }
fn default_browser_window_controls() -> String { crate::ZBROWSER_DEFAULT_WINDOW_CONTROLS.into() }
fn default_browser_beam_style() -> String { crate::ZBROWSER_DEFAULT_BEAM_STYLE.into() }
fn default_browser_beam_color() -> String { crate::ZBROWSER_DEFAULT_BEAM_COLOR.into() }
fn default_browser_beam_strength() -> f32 { crate::ZBROWSER_DEFAULT_BEAM_STRENGTH }
fn default_browser_cursor_style() -> String { crate::ZBROWSER_DEFAULT_CURSOR_STYLE.into() }
fn default_browser_cursor_size() -> u16 { crate::ZBROWSER_DEFAULT_CURSOR_SIZE_PX }
fn default_browser_menu_position() -> String { crate::ZBROWSER_DEFAULT_MENU_POSITION.into() }

/// Workspace operational view customization (Cron schedules, Agent Roster,
/// Model Fallback chain, MCP Servers cards, and Visual Agent Builder).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceViewsSlotConfig {
    #[serde(default = "default_cron_card_style")]
    pub cron_card_style: String,
    #[serde(default = "default_agent_roster_style")]
    pub agent_roster_style: String,
    #[serde(default = "default_model_fallback_style")]
    pub model_fallback_style: String,
    #[serde(default = "default_mcp_servers_style")]
    pub mcp_servers_style: String,
    #[serde(default = "default_agent_builder_style")]
    pub agent_builder_style: String,
}

impl Default for WorkspaceViewsSlotConfig {
    fn default() -> Self {
        Self {
            cron_card_style: default_cron_card_style(),
            agent_roster_style: default_agent_roster_style(),
            model_fallback_style: default_model_fallback_style(),
            mcp_servers_style: default_mcp_servers_style(),
            agent_builder_style: default_agent_builder_style(),
        }
    }
}

fn default_cron_card_style() -> String { "uistacks_scheduled_task".into() }
fn default_agent_roster_style() -> String { "uistacks_agent_roster".into() }
fn default_model_fallback_style() -> String { "uistacks_model_fallback".into() }
fn default_mcp_servers_style() -> String { "uistacks_mcp_servers".into() }
fn default_agent_builder_style() -> String { "uistacks_agent_builder".into() }

/// Unified Knowledge Graph Workbench appearance customization (visual style, hover labels, layout, HUD, node sizing & overlays).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KnowledgeGraphSlotConfig {
    #[serde(default = "default_graph_style")]
    pub graph_style: String,
    #[serde(default = "default_graph_label_mode")]
    pub label_mode: String,
    #[serde(default = "default_graph_layout")]
    pub default_layout: String,
    #[serde(default = "default_graph_size_metric")]
    pub size_metric: String,
    #[serde(default = "default_graph_hud_style")]
    pub hud_style: String,
    #[serde(default = "default_true_ui")]
    pub show_community_hulls: bool,
    #[serde(default = "default_true_ui")]
    pub show_arrows: bool,
    #[serde(default = "default_true_ui")]
    pub show_labels: bool,
    #[serde(default = "default_true_ui")]
    pub show_glow: bool,
    #[serde(default = "default_true_ui")]
    pub show_particles: bool,
    #[serde(default)]
    pub curved_links: bool,
    #[serde(default = "default_true_ui")]
    pub show_space_field: bool,
}

impl Default for KnowledgeGraphSlotConfig {
    fn default() -> Self {
        Self {
            graph_style: default_graph_style(),
            label_mode: default_graph_label_mode(),
            default_layout: default_graph_layout(),
            size_metric: default_graph_size_metric(),
            hud_style: default_graph_hud_style(),
            show_community_hulls: true,
            show_arrows: true,
            show_labels: true,
            show_glow: true,
            show_particles: true,
            curved_links: false,
            show_space_field: true,
        }
    }
}

fn default_graph_style() -> String { "universe".into() }
fn default_graph_label_mode() -> String { "hover_connected".into() }
fn default_graph_layout() -> String { "clusters".into() }
fn default_graph_size_metric() -> String { "uniform".into() }
fn default_graph_hud_style() -> String { "minimal_strip".into() }

/// Global Right Preview Sidebar configuration (Documents, Sheets, Markdown, Code & Live Websites).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PreviewSidebarSlotConfig {
    /// Outer panel geometry: `attached_split` | `floating_sheet` | `frosted_glass` | `minimal_canvas`
    #[serde(default = "default_preview_shell_style")]
    pub shell_style: String,
    /// Multi-tab strip style: `pill_tabs` | `underline_tabs` | `minimal_text` | `compact_chips`
    #[serde(default = "default_preview_tab_style")]
    pub tab_style: String,
    /// Split pane width preset: `compact` (38%) | `balanced` (46%) | `wide` (56%)
    #[serde(default = "default_preview_width_preset")]
    pub width_preset: String,
    /// Open/close transition motion: `smooth_glide` | `spring_snap` | `crisp_fade` | `instant`
    #[serde(default = "default_preview_animation_style")]
    pub animation_style: String,
    /// Page/Slide corner counter style: `floating_pill` | `minimal_corner` | `hidden`
    #[serde(default = "default_preview_page_badge_style")]
    pub page_badge_style: String,
    /// Automatically hide the floating right dock while the Preview Sidebar is open
    #[serde(default = "default_true_ui")]
    pub auto_hide_dock: bool,
    /// Show the `+` quick-open tab button for pasting website URLs or picking workspace/Hub files
    #[serde(default = "default_true_ui")]
    pub show_open_new_tab_button: bool,
    /// Show a subtle inline side-preview icon next to external website links in Chat Markdown
    #[serde(default = "default_true_ui")]
    pub show_website_preview_trigger: bool,
    /// Open non-download local/Hub document links directly in the Global Preview Sidebar
    #[serde(default = "default_true_ui")]
    pub open_local_links_in_sidebar: bool,
}

impl Default for PreviewSidebarSlotConfig {
    fn default() -> Self {
        Self {
            shell_style: default_preview_shell_style(),
            tab_style: default_preview_tab_style(),
            width_preset: default_preview_width_preset(),
            animation_style: default_preview_animation_style(),
            page_badge_style: default_preview_page_badge_style(),
            auto_hide_dock: true,
            show_open_new_tab_button: true,
            show_website_preview_trigger: true,
            open_local_links_in_sidebar: true,
        }
    }
}

fn default_preview_shell_style() -> String { "attached_split".into() }
fn default_preview_tab_style() -> String { "pill_tabs".into() }
fn default_preview_width_preset() -> String { "balanced".into() }
fn default_preview_animation_style() -> String { "smooth_glide".into() }
fn default_preview_page_badge_style() -> String { "floating_pill".into() }

/// Custom themed Desktop App Top Bar (Minimize / Maximize / Restore / Close + Drag Strip + Zoom Pill).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DesktopTitlebarSlotConfig {
    /// Display placement mode: `pinned` | `auto_hide` | `sidebar_integrated`
    #[serde(default = "default_desktop_titlebar_layout_mode")]
    pub layout_mode: String,
    /// Bar surface variant: `minimal` | `surface_bar` | `glass_bar` | `accent_line`
    #[serde(default = "default_desktop_titlebar_style")]
    pub style: String,
    /// Window control button variant: `minimal_icons` | `soft_pills` | `bordered_keys` | `accent_close` | `macos_dots`
    #[serde(default = "default_desktop_titlebar_controls_style")]
    pub controls_style: String,
    /// Placement of window controls: `right` | `left`
    #[serde(default = "default_desktop_titlebar_controls_side")]
    pub controls_side: String,
    /// Titlebar height in pixels (`28..=46`, default `34`)
    #[serde(default = "default_desktop_titlebar_height_px")]
    pub height_px: u16,
    /// Legacy combined brand toggle retained for backwards-compatible deserialization
    #[serde(default = "default_true_ui")]
    pub show_brand: bool,
    /// Show the theme-adaptive Kitsune emblem icon in the top bar
    #[serde(default = "default_true_ui")]
    pub show_logo: bool,
    /// Show the Zenko wordmark title in the top bar
    #[serde(default = "default_true_ui")]
    pub show_title: bool,
    /// Show the active chat title or active workspace view centered in the drag strip
    #[serde(default = "default_true_ui")]
    pub show_active_context: bool,
    /// Show compact `- 100% +` zoom quick controls inside the top bar
    #[serde(default = "default_true_ui")]
    pub show_zoom_controls: bool,
    /// Visual variant for the top bar zoom button control: `bordered_pill` | `borderless` | `soft_surface` | `minimal_ghost` | `segmented`
    #[serde(default = "default_desktop_titlebar_zoom_style")]
    pub zoom_style: String,
    /// Outer border stroke for the floating rounded Zenko Desktop window:
    /// `transparent` (borderless rounded, default) | `theme_subtle` | `theme_crisp` | `theme_accent`
    #[serde(default = "default_desktop_window_border_style")]
    pub window_border_style: String,
    /// Also display the themed top bar when opened in a regular web browser (always active in Zenko Desktop)
    #[serde(default)]
    pub show_in_browser: bool,
}

impl Default for DesktopTitlebarSlotConfig {
    fn default() -> Self {
        Self {
            layout_mode: default_desktop_titlebar_layout_mode(),
            style: default_desktop_titlebar_style(),
            controls_style: default_desktop_titlebar_controls_style(),
            controls_side: default_desktop_titlebar_controls_side(),
            height_px: default_desktop_titlebar_height_px(),
            show_brand: true,
            show_logo: true,
            show_title: true,
            show_active_context: true,
            show_zoom_controls: true,
            zoom_style: default_desktop_titlebar_zoom_style(),
            window_border_style: default_desktop_window_border_style(),
            show_in_browser: false,
        }
    }
}

fn default_desktop_titlebar_layout_mode() -> String { "pinned".into() }
fn default_desktop_titlebar_style() -> String { "minimal".into() }
fn default_desktop_titlebar_controls_style() -> String { "minimal_icons".into() }
fn default_desktop_titlebar_controls_side() -> String { "right".into() }
fn default_desktop_titlebar_zoom_style() -> String { "bordered_pill".into() }
fn default_desktop_window_border_style() -> String {
    crate::constants::DEFAULT_DESKTOP_WINDOW_BORDER_STYLE.into()
}
fn default_desktop_titlebar_height_px() -> u16 {
    crate::constants::DEFAULT_DESKTOP_TITLEBAR_HEIGHT_PX
}

/// Per-component structural customization (colors & fonts strictly inherit global theme).
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ComponentSlots {
    #[serde(default)]
    pub composer: ComposerSlotConfig,
    #[serde(default)]
    pub left_menubar: LeftMenubarSlotConfig,
    #[serde(default)]
    pub right_menubar: RightMenubarSlotConfig,
    #[serde(default)]
    pub preview_sidebar: PreviewSidebarSlotConfig,
    #[serde(default)]
    pub desktop_titlebar: DesktopTitlebarSlotConfig,
    #[serde(default)]
    pub chat_page: ChatPageSlotConfig,
    #[serde(default)]
    pub dashboard: DashboardSlotConfig,
    #[serde(default)]
    pub browser: BrowserSlotConfig,
    #[serde(default)]
    pub workspace_views: WorkspaceViewsSlotConfig,
    #[serde(default)]
    pub knowledge_graph: KnowledgeGraphSlotConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UiCustomization {
    #[serde(default)]
    pub mode: ThemeMode,
    #[serde(default = "default_preset_id")]
    pub preset_id: String,
    #[serde(default = "default_zenko_style_preset")]
    pub zenko_style_preset: String,
    pub colors: ColorTokens,
    #[serde(default)]
    pub buttons: ButtonCustomization,
    #[serde(default)]
    pub icons: IconCustomization,
    #[serde(default)]
    pub surface: SurfaceCustomization,
    #[serde(default)]
    pub typography: TypographyConfig,
    #[serde(default)]
    pub layout: LayoutCustomization,
    #[serde(default)]
    pub motion: MotionCustomization,
    #[serde(default)]
    pub widgets: WidgetToggles,
    #[serde(default)]
    pub components: ComponentSlots,
}

fn default_preset_id() -> String {
    crate::constants::DEFAULT_THEME_PRESET.to_string()
}

fn default_zenko_style_preset() -> String {
    crate::constants::DEFAULT_ZENKO_STYLE_PRESET.to_string()
}

impl Default for UiCustomization {
    fn default() -> Self {
        Self::preset(crate::constants::DEFAULT_THEME_PRESET)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UiProfile {
    pub id: String,
    pub name: String,
    pub is_active: bool,
    pub config: UiCustomization,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct ThemeSwatch {
    pub bg: &'static str,
    pub surface: &'static str,
    pub card: &'static str,
    pub border: &'static str,
    pub fg: &'static str,
    pub muted: &'static str,
    pub primary: &'static str,
    pub primary_fg: &'static str,
}

impl ThemeSwatch {
    fn to_color_tokens(self, mode: ThemeMode) -> ColorTokens {
        let is_light = matches!(mode, ThemeMode::Light);
        ColorTokens {
            background: self.bg.into(),
            surface: self.surface.into(),
            card: self.card.into(),
            border: self.border.into(),
            foreground: self.fg.into(),
            muted: self.muted.into(),
            primary: self.primary.into(),
            primary_foreground: self.primary_fg.into(),
            accent: self.primary.into(),
            destructive: if is_light { "#dc2626" } else { "#ef4444" }.into(),
            success: if is_light { "#16a34a" } else { "#22c55e" }.into(),
            warning: if is_light { "#d97706" } else { "#f59e0b" }.into(),
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct ThemePresetMeta {
    pub id: &'static str,
    pub label: &'static str,
    pub author: &'static str,
    pub dark: ThemeSwatch,
    pub light: ThemeSwatch,
}

/// Declarative catalog of Zenko color themes.
/// Each theme family defines both Dark and Light palettes following strict 60/30/10 contrast.
pub const THEME_FAMILIES: &[ThemePresetMeta] = &[
    ThemePresetMeta {
        id: "zenko_vermilion",
        label: "Zenko Vermilion",
        author: "",
        dark: ThemeSwatch {
            bg: "#0a0a0b",
            surface: "#0f0f11",
            card: "#141417",
            border: "#222227",
            fg: "#f5f5f6",
            muted: "#8a8a93",
            primary: "#ea5829",
            primary_fg: "#ffffff",
        },
        light: ThemeSwatch {
            bg: "#fafafa",
            surface: "#f1f1f4",
            card: "#ffffff",
            border: "#e2e2e7",
            fg: "#0b0b0d",
            muted: "#6b6b76",
            primary: "#ea5829",
            primary_fg: "#ffffff",
        },
    },
    ThemePresetMeta {
        id: "pure_oled",
        label: "Pure OLED Flame",
        author: "",
        dark: ThemeSwatch {
            bg: "#000000",
            surface: "#08080a",
            card: "#0e0e11",
            border: "#1e1e24",
            fg: "#ffffff",
            muted: "#8e8e97",
            primary: "#ff5a26",
            primary_fg: "#ffffff",
        },
        light: ThemeSwatch {
            bg: "#ffffff",
            surface: "#f5f5f7",
            card: "#ffffff",
            border: "#e5e5ea",
            fg: "#050506",
            muted: "#6e6e77",
            primary: "#ff5a26",
            primary_fg: "#ffffff",
        },
    },
    ThemePresetMeta {
        id: "obsidian_zinc",
        label: "Obsidian Mono",
        author: "",
        dark: ThemeSwatch {
            bg: "#09090b",
            surface: "#0e0e11",
            card: "#141418",
            border: "#232329",
            fg: "#fafafa",
            muted: "#8e8e97",
            primary: "#e4e4e7",
            primary_fg: "#09090b",
        },
        light: ThemeSwatch {
            bg: "#f8fafc",
            surface: "#eef2f6",
            card: "#ffffff",
            border: "#dfe5ed",
            fg: "#0f172a",
            muted: "#64748b",
            primary: "#0f172a",
            primary_fg: "#ffffff",
        },
    },
    ThemePresetMeta {
        id: "warm_terracotta",
        label: "Warm Terracotta",
        author: "",
        dark: ThemeSwatch {
            bg: "#0e0c0a",
            surface: "#15120f",
            card: "#1c1814",
            border: "#2e2721",
            fg: "#f8f4ef",
            muted: "#9d9287",
            primary: "#d95b26",
            primary_fg: "#ffffff",
        },
        light: ThemeSwatch {
            bg: "#f7f5f0",
            surface: "#ede9e0",
            card: "#ffffff",
            border: "#dfdad0",
            fg: "#1c1917",
            muted: "#78716c",
            primary: "#c2410c",
            primary_fg: "#ffffff",
        },
    },
    ThemePresetMeta {
        id: "amber_forge",
        label: "Amber Forge",
        author: "",
        dark: ThemeSwatch {
            bg: "#0d0b08",
            surface: "#13100b",
            card: "#19150f",
            border: "#2c2419",
            fg: "#faf5eb",
            muted: "#a69882",
            primary: "#f59e0b",
            primary_fg: "#0d0b08",
        },
        light: ThemeSwatch {
            bg: "#fbf9f4",
            surface: "#f3eee3",
            card: "#ffffff",
            border: "#e5dccb",
            fg: "#1c160b",
            muted: "#7c6f59",
            primary: "#d97706",
            primary_fg: "#ffffff",
        },
    },
    ThemePresetMeta {
        id: "crimson_noir",
        label: "Crimson Noir",
        author: "",
        dark: ThemeSwatch {
            bg: "#0b090a",
            surface: "#120e10",
            card: "#171214",
            border: "#2a1f24",
            fg: "#fafafa",
            muted: "#a08b94",
            primary: "#e11d48",
            primary_fg: "#ffffff",
        },
        light: ThemeSwatch {
            bg: "#fbf8f9",
            surface: "#f4ecef",
            card: "#ffffff",
            border: "#e6d8de",
            fg: "#190c11",
            muted: "#7d646f",
            primary: "#e11d48",
            primary_fg: "#ffffff",
        },
    },
    ThemePresetMeta {
        id: "emerald_terminal",
        label: "Emerald Term",
        author: "",
        dark: ThemeSwatch {
            bg: "#070c0a",
            surface: "#0b120f",
            card: "#101915",
            border: "#1c2d25",
            fg: "#f0fdf4",
            muted: "#7f9c8d",
            primary: "#10b981",
            primary_fg: "#052016",
        },
        light: ThemeSwatch {
            bg: "#f6f8f6",
            surface: "#eaefea",
            card: "#ffffff",
            border: "#d9e2da",
            fg: "#101914",
            muted: "#5b6b61",
            primary: "#059669",
            primary_fg: "#ffffff",
        },
    },
    ThemePresetMeta {
        id: "midnight_indigo",
        label: "Midnight Slate",
        author: "",
        dark: ThemeSwatch {
            bg: "#0a0c14",
            surface: "#0f121d",
            card: "#141826",
            border: "#242a40",
            fg: "#f1f5f9",
            muted: "#8c96b0",
            primary: "#818cf8",
            primary_fg: "#0a0c14",
        },
        light: ThemeSwatch {
            bg: "#f7f8fc",
            surface: "#edf0f9",
            card: "#ffffff",
            border: "#dce1f1",
            fg: "#0f1426",
            muted: "#646d8a",
            primary: "#4f46e5",
            primary_fg: "#ffffff",
        },
    },
    ThemePresetMeta {
        id: "tokyo_night",
        label: "Tokyo Night",
        author: "enkia",
        dark: ThemeSwatch {
            bg: "#1a1b26",
            surface: "#16161e",
            card: "#24283b",
            border: "#2f3549",
            fg: "#c0caf5",
            muted: "#7f85a3",
            primary: "#7aa2f7",
            primary_fg: "#15161e",
        },
        light: ThemeSwatch {
            bg: "#e6e7ed",
            surface: "#d9dbe3",
            card: "#f2f3f7",
            border: "#c4c7d4",
            fg: "#343b58",
            muted: "#5c6380",
            primary: "#2e7de9",
            primary_fg: "#ffffff",
        },
    },
    ThemePresetMeta {
        id: "aura_theme",
        label: "Aura Theme",
        author: "Dalton Menezes",
        dark: ThemeSwatch {
            bg: "#15141b",
            surface: "#110f18",
            card: "#1c1b22",
            border: "#29263c",
            fg: "#edecee",
            muted: "#8b86a3",
            primary: "#a277ff",
            primary_fg: "#15141b",
        },
        light: ThemeSwatch {
            bg: "#f7f5fc",
            surface: "#eeebf7",
            card: "#ffffff",
            border: "#ddd6ee",
            fg: "#1c1829",
            muted: "#645c7d",
            primary: "#7b4dff",
            primary_fg: "#ffffff",
        },
    },
    ThemePresetMeta {
        id: "dobri_next",
        label: "Dobri Next",
        author: "sldobri",
        dark: ThemeSwatch {
            bg: "#090b10",
            surface: "#0f1219",
            card: "#151923",
            border: "#252c3d",
            fg: "#ced5e5",
            muted: "#8490ab",
            primary: "#6e9eff",
            primary_fg: "#090b10",
        },
        light: ThemeSwatch {
            bg: "#f4f6fa",
            surface: "#e9edf5",
            card: "#ffffff",
            border: "#d3dbe8",
            fg: "#131926",
            muted: "#58657d",
            primary: "#3b6fd8",
            primary_fg: "#ffffff",
        },
    },
    ThemePresetMeta {
        id: "deepdark_material",
        label: "Deepdark Material",
        author: "Nimda",
        dark: ThemeSwatch {
            bg: "#111111",
            surface: "#171717",
            card: "#1d1d1d",
            border: "#2b2b2b",
            fg: "#eeffff",
            muted: "#8c9699",
            primary: "#80cbc4",
            primary_fg: "#0f1918",
        },
        light: ThemeSwatch {
            bg: "#f5f8f8",
            surface: "#e9f0f0",
            card: "#ffffff",
            border: "#d3e0e0",
            fg: "#172021",
            muted: "#586b6d",
            primary: "#00897b",
            primary_fg: "#ffffff",
        },
    },
    ThemePresetMeta {
        id: "lunar_pink",
        label: "Lunar Pink",
        author: "Nícolas D. Schmidt",
        dark: ThemeSwatch {
            bg: "#110d18",
            surface: "#171122",
            card: "#1f172d",
            border: "#322547",
            fg: "#f7eef5",
            muted: "#9e8cb0",
            primary: "#ff66b3",
            primary_fg: "#160a14",
        },
        light: ThemeSwatch {
            bg: "#fcf6fa",
            surface: "#f5eaf1",
            card: "#ffffff",
            border: "#e8d3e1",
            fg: "#231424",
            muted: "#765d78",
            primary: "#d6297f",
            primary_fg: "#ffffff",
        },
    },
    ThemePresetMeta {
        id: "light_pink",
        label: "Light Pink",
        author: "mgwg",
        dark: ThemeSwatch {
            bg: "#161013",
            surface: "#1e161a",
            card: "#271d22",
            border: "#3d2d35",
            fg: "#fcf2f5",
            muted: "#ad8e9b",
            primary: "#ff8ab5",
            primary_fg: "#1d0f15",
        },
        light: ThemeSwatch {
            bg: "#fff6f8",
            surface: "#fcebf0",
            card: "#ffffff",
            border: "#f1d3dd",
            fg: "#2d1a22",
            muted: "#7f5b69",
            primary: "#e05288",
            primary_fg: "#ffffff",
        },
    },
    ThemePresetMeta {
        id: "spirited_away",
        label: "Spirited Away",
        author: "Maxfield Walker",
        dark: ThemeSwatch {
            bg: "#161b24",
            surface: "#1c222e",
            card: "#232a38",
            border: "#323c4f",
            fg: "#f0e8dc",
            muted: "#959dad",
            primary: "#e57a73",
            primary_fg: "#161b24",
        },
        light: ThemeSwatch {
            bg: "#f8f4ee",
            surface: "#efe9df",
            card: "#ffffff",
            border: "#ddd4c7",
            fg: "#1f2430",
            muted: "#656d7d",
            primary: "#c94c4c",
            primary_fg: "#ffffff",
        },
    },
    ThemePresetMeta {
        id: "celestial",
        label: "Celestial",
        author: "Varun A P",
        dark: ThemeSwatch {
            bg: "#0b0c0f",
            surface: "#111319",
            card: "#171a22",
            border: "#262b38",
            fg: "#ebeef5",
            muted: "#878fa3",
            primary: "#f06586",
            primary_fg: "#0b0c0f",
        },
        light: ThemeSwatch {
            bg: "#f7f7fb",
            surface: "#ededf5",
            card: "#ffffff",
            border: "#dcdce8",
            fg: "#131520",
            muted: "#5f6478",
            primary: "#d63b64",
            primary_fg: "#ffffff",
        },
    },
    ThemePresetMeta {
        id: "vesper",
        label: "Vesper",
        author: "Rauno Freiberg",
        dark: ThemeSwatch {
            bg: "#101010",
            surface: "#161616",
            card: "#1c1c1c",
            border: "#282828",
            fg: "#ffffff",
            muted: "#a0a0a0",
            primary: "#ffc799",
            primary_fg: "#101010",
        },
        light: ThemeSwatch {
            bg: "#faf8f6",
            surface: "#f1ede8",
            card: "#ffffff",
            border: "#e2dcd5",
            fg: "#121212",
            muted: "#6e6a65",
            primary: "#c46220",
            primary_fg: "#ffffff",
        },
    },
    ThemePresetMeta {
        id: "houston",
        label: "Houston",
        author: "Astro",
        dark: ThemeSwatch {
            bg: "#17191e",
            surface: "#1d2027",
            card: "#232730",
            border: "#313644",
            fg: "#eef0f9",
            muted: "#858b98",
            primary: "#4bf3c8",
            primary_fg: "#111317",
        },
        light: ThemeSwatch {
            bg: "#f5f9f8",
            surface: "#e9f2f0",
            card: "#ffffff",
            border: "#d2e2de",
            fg: "#14181e",
            muted: "#586370",
            primary: "#0d8a72",
            primary_fg: "#ffffff",
        },
    },
    ThemePresetMeta {
        id: "ubuntu_vscode",
        label: "Ubuntu",
        author: "Thiago Lúcio Bittencourt",
        dark: ThemeSwatch {
            bg: "#2c001e",
            surface: "#350927",
            card: "#401031",
            border: "#5c214a",
            fg: "#ffffff",
            muted: "#c6b2bf",
            primary: "#e95420",
            primary_fg: "#ffffff",
        },
        light: ThemeSwatch {
            bg: "#faf8f7",
            surface: "#f1ecea",
            card: "#ffffff",
            border: "#dfd6d2",
            fg: "#2c001e",
            muted: "#74636d",
            primary: "#e95420",
            primary_fg: "#ffffff",
        },
    },
];

impl UiCustomization {
    pub fn builtin_presets() -> Vec<ThemePresetMeta> {
        THEME_FAMILIES.to_vec()
    }

    /// Resolve a preset identifier (including legacy split dark/light aliases) into a
    /// canonical family id and an optional implied mode override.
    pub fn resolve_preset_alias(id: &str) -> (&'static str, Option<ThemeMode>) {
        match id {
            "zenko_daylight" | "paper_daylight" => ("zenko_vermilion", Some(ThemeMode::Light)),
            "warm_alabaster" => ("warm_terracotta", Some(ThemeMode::Light)),
            "slate_daylight" => ("obsidian_zinc", Some(ThemeMode::Light)),
            "sage_daylight" => ("emerald_terminal", Some(ThemeMode::Light)),
            "rose_quartz" => ("crimson_noir", Some(ThemeMode::Dark)),
            "nordic_frost" => ("midnight_indigo", Some(ThemeMode::Dark)),
            other => {
                let family = THEME_FAMILIES
                    .iter()
                    .find(|f| f.id == other)
                    .unwrap_or(&THEME_FAMILIES[0]);
                (family.id, None)
            }
        }
    }

    pub fn preset_with_mode(id: &str, requested_mode: Option<ThemeMode>) -> Self {
        let (canonical_id, legacy_mode) = Self::resolve_preset_alias(id);
        let family = THEME_FAMILIES
            .iter()
            .find(|f| f.id == canonical_id)
            .unwrap_or(&THEME_FAMILIES[0]);
        let mode = requested_mode.or(legacy_mode).unwrap_or(ThemeMode::Dark);
        let swatch = match mode {
            ThemeMode::Light => family.light,
            ThemeMode::Dark | ThemeMode::System => family.dark,
        };

        Self {
            mode,
            preset_id: family.id.to_string(),
            zenko_style_preset: default_zenko_style_preset(),
            colors: swatch.to_color_tokens(mode),
            buttons: ButtonCustomization::default(),
            icons: IconCustomization::default(),
            surface: SurfaceCustomization::default(),
            typography: TypographyConfig::default(),
            layout: LayoutCustomization::default(),
            motion: MotionCustomization::default(),
            widgets: WidgetToggles::default(),
            components: ComponentSlots::default(),
        }
    }

    pub fn preset(id: &str) -> Self {
        Self::preset_with_mode(id, None)
    }

    pub fn ui_font_stack(&self) -> &'static str {
        match self.typography.ui_font.as_str() {
            "geist" => "'Space Grotesk', 'Plus Jakarta Sans', ui-sans-serif, system-ui, sans-serif",
            "jakarta" => "'Plus Jakarta Sans', 'Inter', ui-sans-serif, system-ui, sans-serif",
            "halden" => "'Halden', 'Plus Jakarta Sans', ui-sans-serif, system-ui, sans-serif",
            "rondel" => "'Rondel', 'Plus Jakarta Sans', ui-sans-serif, system-ui, sans-serif",
            "mallow" => "'Mallow', 'Plus Jakarta Sans', ui-sans-serif, system-ui, sans-serif",
            "strata" => "'Strata', 'Plus Jakarta Sans', ui-sans-serif, system-ui, sans-serif",
            "vector" => "'Vector', 'Space Grotesk', ui-sans-serif, system-ui, sans-serif",
            "folio" => "'Folio', ui-serif, Georgia, Cambria, serif",
            "meridian" => "'Meridian', ui-serif, Georgia, Cambria, serif",
            "ledger" => "'Ledger', ui-serif, Georgia, Cambria, serif",
            "opaline" => "'Opaline', ui-serif, Georgia, Cambria, serif",
            "vesper" => "'Vesper', 'Space Grotesk', ui-sans-serif, system-ui, sans-serif",
            "orbit" => "'Orbit', 'Space Grotesk', ui-sans-serif, system-ui, sans-serif",
            "diode" => "'Diode', 'Space Grotesk', ui-sans-serif, system-ui, sans-serif",
            "serif" => "ui-serif, Georgia, Cambria, 'Times New Roman', serif",
            "system" => "system-ui, -apple-system, BlinkMacSystemFont, 'Segoe UI', sans-serif",
            "obel_mono" | "mono" => "'Obel Mono', 'JetBrains Mono', ui-monospace, SFMono-Regular, Menlo, monospace",
            _ => "'Plus Jakarta Sans', 'Inter', ui-sans-serif, system-ui, -apple-system, sans-serif",
        }
    }

    pub fn mono_font_stack(&self) -> &'static str {
        match self.typography.mono_font.as_str() {
            "obel_mono" => "'Obel Mono', 'JetBrains Mono', ui-monospace, SFMono-Regular, Menlo, monospace",
            "signal" => "'Signal', 'JetBrains Mono', ui-monospace, SFMono-Regular, Menlo, monospace",
            "tally" => "'Tally', 'JetBrains Mono', ui-monospace, SFMono-Regular, Menlo, monospace",
            "fathom" => "'Fathom', 'JetBrains Mono', ui-monospace, SFMono-Regular, Menlo, monospace",
            "fira" => "'Fira Code', ui-monospace, SFMono-Regular, Menlo, monospace",
            "cascadia" => "'Cascadia Code', ui-monospace, SFMono-Regular, Menlo, monospace",
            "system" => "ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace",
            _ => "'JetBrains Mono', ui-monospace, SFMono-Regular, Menlo, Consolas, monospace",
        }
    }

    pub fn to_css_vars(&self) -> String {
        let radius = self.surface.radius_px.min(24);
        let radius_sm = radius.saturating_sub(4).max(2);
        let radius_lg = (radius + 4).min(28);
        let base_size = self.typography.base_size_px.clamp(12, 18);
        let icon_size = self.icons.size_px.clamp(12, 24);
        let icon_stroke = self.icons.stroke_width.clamp(1.0, 2.5);
        let (motion_ms, motion_ease) = match self.motion.preset {
            MotionPreset::Snappy => (140, "cubic-bezier(0.2, 0.8, 0.2, 1)"),
            MotionPreset::FluidSpring => (260, "cubic-bezier(0.34, 1.4, 0.64, 1)"),
            MotionPreset::Reduced => (80, "linear"),
            MotionPreset::Instant => (0, "linear"),
        };

        let active_accent = if self.colors.accent.trim().is_empty() {
            &self.colors.primary
        } else {
            &self.colors.accent
        };
        let sanitized_accent = sanitize_css_value(active_accent);

        format!(
            "--bg:{bg};--surface:{surface};--card:{card};--border:{border};--fg:{fg};--muted:{muted};\
             --primary:{primary};--primary-fg:{primary_fg};--accent:{accent};\
             --destructive:{destructive};--success:{success};--warning:{warning};\
             --radius:{radius}px;--radius-sm:{radius_sm}px;--radius-lg:{radius_lg}px;\
             --font-sans:{font_sans};--font-mono:{font_mono};--text-base:{base_size}px;\
             --icon-size:{icon_size}px;--icon-stroke:{icon_stroke:.2};\
             --motion-ms:{motion_ms}ms;--motion-ease:{motion_ease};",
            bg = sanitize_css_value(&self.colors.background),
            surface = sanitize_css_value(&self.colors.surface),
            card = sanitize_css_value(&self.colors.card),
            border = sanitize_css_value(&self.colors.border),
            fg = sanitize_css_value(&self.colors.foreground),
            muted = sanitize_css_value(&self.colors.muted),
            primary = sanitized_accent,
            primary_fg = sanitize_css_value(&self.colors.primary_foreground),
            accent = sanitized_accent,
            destructive = sanitize_css_value(&self.colors.destructive),
            success = sanitize_css_value(&self.colors.success),
            warning = sanitize_css_value(&self.colors.warning),
            font_sans = self.ui_font_stack(),
            font_mono = self.mono_font_stack(),
        )
    }
}

fn sanitize_css_value(raw: &str) -> String {
    let trimmed = raw.trim();
    let lower = trimmed.to_ascii_lowercase();
    // Strictly allow only safe CSS color/value syntax; reject url(...), expression(...), @import, or escapes.
    let forbidden = lower.contains("url(")
        || lower.contains("expression(")
        || lower.contains("javascript:")
        || lower.contains("data:")
        || lower.contains("//")
        || lower.contains("/*");
    if forbidden {
        return String::from("transparent");
    }
    let cleaned: String = trimmed
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '#' | '(' | ')' | '%' | '.' | ',' | ' ' | '-' | '/'))
        .collect();
    if cleaned.is_empty() {
        String::from("transparent")
    } else {
        cleaned
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_ui_customization_deserializes_with_beui_defaults() {
        let legacy_json = serde_json::json!({
            "mode": "dark",
            "preset_id": "zenko_vermilion",
            "colors": UiCustomization::default().colors,
            "surface": { "card_style": "bordered", "bg_pattern": "clean", "radius_px": 10 },
            "motion": { "preset": "snappy", "orb_style": "liquid_halo" },
            "components": {
                "chat_page": {
                    "background": "clean",
                    "content_width": "balanced",
                    "user_bubble": "soft_card",
                    "thinking_style": "collapsible_steps",
                    "tool_card_style": "pill_chips",
                    "show_avatars": true
                }
            }
        });

        let parsed: UiCustomization = serde_json::from_value(legacy_json).expect("legacy profile");
        assert_eq!(parsed.zenko_style_preset, "zenko_signature");
        assert_eq!(parsed.components.chat_page.scroller_style, "chatcn_scroll");
        assert_eq!(parsed.components.chat_page.streaming_style, "aui_streaming_text");
        assert_eq!(parsed.components.chat_page.emphasis_style, "accent");
        assert_eq!(parsed.components.chat_page.heading_style, "accent_underline");
        assert_eq!(parsed.surface.input_caret_style, "glow_beam");
        assert_eq!(parsed.surface.scroll_indicator, "skiper87_fade");
        assert_eq!(parsed.motion.theme_toggle_icon, "default");
        assert_eq!(parsed.components.composer.border_animation, "accent_orbit");
        assert_eq!(parsed.components.composer.animation_trigger, "while_working");
        assert_eq!(parsed.components.composer.beam_color_variant, "colorful");
        assert!(parsed.components.composer.show_concise_toggle);
        assert!(parsed.components.composer.show_thinking_control);
        assert!(!parsed.components.right_menubar.show_streaming_toggle);
        assert!(!parsed.components.right_menubar.show_zmode_control);
        assert!(!parsed.components.right_menubar.show_policy_control);
        assert_eq!(parsed.components.composer.concise_button_style, "minimal_ghost");
        assert_eq!(parsed.components.composer.concise_button_shape, "square");
        assert_eq!(parsed.components.composer.concise_button_chrome, "border_only");
        assert_eq!(parsed.components.composer.concise_button_accent, "");
        assert_eq!(parsed.components.chat_page.task_list_style, "minimal_rings");
        assert_eq!(parsed.components.chat_page.question_style, "aui_question_flow");
        assert_eq!(parsed.components.chat_page.error_state_style, "aui_error_card");
        assert_eq!(parsed.components.chat_page.stopped_run_style, "aui_stopped_run");
        assert_eq!(parsed.components.chat_page.file_tree_style, "minimal_flat");
        assert_eq!(parsed.components.chat_page.web_search_style, "minimal_links");
        assert_eq!(parsed.components.chat_page.approval_style, "drawer_hold_confirm");
        assert_eq!(parsed.components.chat_page.chatcn_questionnaire_variant, "drawer_option_list");
        assert_eq!(parsed.components.chat_page.chatcn_error_state_variant, "drawer_minimal_strip");
        assert_eq!(parsed.components.chat_page.chatcn_subagent_variant, "drawer_worker_rows");
        assert_eq!(parsed.components.chat_page.composer_queue_style, "drawer_mono_stack");
        assert!(parsed.components.chat_page.composer_drawer_auto_expand_blocking);
        assert!(parsed.components.chat_page.composer_drawer_show_switcher);
        assert_eq!(parsed.components.chat_page.composer_drawer_switcher_style, "minimal_text");
        assert!(!parsed.components.chat_page.composer_drawer_header_divider);
        assert_eq!(parsed.components.chat_page.composer_drawer_animation, "inherit");
        assert_eq!(parsed.components.chat_page.composer_drawer_button_shape, "pill");
        assert_eq!(parsed.components.chat_page.composer_drawer_button_style, "ghost");
        assert_eq!(parsed.components.chat_page.composer_drawer_button_size, "balanced");
        assert_eq!(parsed.components.chat_page.activity_style, "aui_tool_call_icon");
        assert_eq!(parsed.components.chat_page.loader_variant, "dot-matrix");
        assert_eq!(parsed.components.dashboard.layout, "bento_grid");
        assert_eq!(parsed.components.dashboard.heatmap_shape, "square");
        assert!(parsed.components.dashboard.show_heatmap);
        assert!(parsed.components.dashboard.show_api_keys);
        assert!(parsed.components.dashboard.show_usage_meter);
        assert_eq!(parsed.surface.tooltip_style, "minimal_glass");
        assert_eq!(parsed.surface.tooltip_shape, "pill");
        assert_eq!(parsed.surface.tooltip_motion, "spring");
        assert!(parsed.surface.show_hover_hints);
        assert_eq!(parsed.components.chat_page.loading_style, "beui_loader");
        assert_eq!(parsed.components.chat_page.message_actions_style, "beui_inline");
        assert_eq!(parsed.components.chat_page.diff_style, "chatcn_diff");
        assert_eq!(parsed.components.chat_page.shell_style, "aui_terminal_block");
        assert_eq!(parsed.components.chat_page.code_block_style, "chatcn_code_block");
        assert_eq!(parsed.components.chat_page.token_format, "compact_decimal");
        assert_eq!(parsed.components.chat_page.skill_badge_style, "segmented_tag");
        assert_eq!(parsed.components.chat_page.skill_badge_placement, "header_inline");
        assert_eq!(parsed.components.chat_page.agent_avatar_frame, "bare");
        assert_eq!(parsed.components.chat_page.agent_avatar_color, "");
        assert_eq!(parsed.components.chat_page.user_avatar, "hidden");
        assert_eq!(parsed.components.chat_page.user_avatar_frame, "bare");
        assert_eq!(parsed.components.chat_page.user_avatar_color, "");
        assert!(parsed.components.chat_page.show_day_separators);
        assert!(parsed.components.chat_page.show_citations);
        assert_eq!(parsed.motion.theme_transition, "circle-blur");
        assert!(parsed.motion.smooth_scroll);
        assert_eq!(parsed.surface.scrollbar_style, "minimal");
        assert_eq!(parsed.surface.tabs_variant, "underline");
        assert_eq!(parsed.surface.accordion_style, "bouncy");
        assert_eq!(parsed.surface.modal_style, "scale");
        assert_eq!(parsed.surface.popover_style, "gooey");
        assert_eq!(parsed.surface.element_chrome, "borderless");
        assert_eq!(parsed.surface.table_style, "striped");
        assert_eq!(parsed.surface.toast_style, "beui_toast_stack");
        assert_eq!(parsed.surface.toast_position, "bottom_right");
        assert_eq!(parsed.surface.card_border_style, "inherit");
        assert_eq!(parsed.surface.card_bg_style, "inherit");
        assert_eq!(parsed.components.chat_page.execution_flow_mode, "split_two_cards");
        assert_eq!(parsed.components.chat_page.chain_card_style, "glass_surface");
        assert_eq!(parsed.components.chat_page.chain_border_style, "hairline");
        assert_eq!(parsed.components.chat_page.chain_bg_fill, "card_solid");
        assert_eq!(parsed.components.chat_page.chain_connector_style, "step_nodes");
        assert!(parsed.components.chat_page.show_intermediate_notes);
        assert!(parsed.components.chat_page.chain_auto_expand_live);
        assert!(parsed.components.chat_page.chain_default_open);
        assert_eq!(parsed.components.composer.thinking_selector_style, "transitions_magnetic_slider");
        assert_eq!(parsed.components.composer.connectors_strip_style, "uistacks_strip");
        assert!(parsed.components.left_menubar.show_search);
        assert!(parsed.components.left_menubar.show_projects);
        assert!(parsed.components.right_menubar.show_search_button);
        assert_eq!(parsed.components.composer.chat_mode_toggle_style, "uistacks_toggle");
        assert_eq!(parsed.components.chat_page.restore_points_style, "uistacks_restore_points");
        assert_eq!(parsed.components.workspace_views.cron_card_style, "uistacks_scheduled_task");
        assert_eq!(parsed.components.workspace_views.agent_roster_style, "uistacks_agent_roster");
        assert_eq!(parsed.components.workspace_views.model_fallback_style, "uistacks_model_fallback");
        assert_eq!(parsed.components.workspace_views.mcp_servers_style, "uistacks_mcp_servers");
        assert_eq!(parsed.components.workspace_views.agent_builder_style, "uistacks_agent_builder");
        assert_eq!(parsed.components.chat_page.divider_style, "classic_line");
        assert_eq!(parsed.components.chat_page.markdown_style, "editorial_warm");
        assert_eq!(parsed.components.chat_page.notice_banner_style, "chatcn_banners");
        assert_eq!(parsed.components.chat_page.selection_toolbar_style, "chatcn_floating");
        assert_eq!(parsed.components.chat_page.rich_blocks_style, "compact_cards");
        assert_eq!(parsed.components.chat_page.chat_style_preset, "split_workbench");
        assert_eq!(parsed.components.chat_page.welcome_layout, "top_hero");
        assert_eq!(parsed.components.chat_page.welcome_starter_style, "hairline_cards");
        assert!(parsed.components.chat_page.welcome_show_glow);
        assert_eq!(parsed.components.chat_page.chat_header_style, "hidden");
        assert_eq!(parsed.components.chat_page.agent_flow_pillar, "parallel_cards");
        assert_eq!(parsed.components.chat_page.mode_indicator_style, "top_hairline");
        assert_eq!(parsed.components.chat_page.mode_float_menu_style, "drawer_plan_bar");
        assert_eq!(parsed.components.chat_page.mode_float_menu_position, "top_center");
        assert!(parsed.components.right_menubar.show_mode_toggle);
        assert!(parsed.components.chat_page.component_chrome.is_empty());
        assert_eq!(parsed.components.chat_page.chat_header_border, "hairline");
        assert_eq!(parsed.components.chat_page.chat_header_bg, "transparent");
        assert_eq!(parsed.components.chat_page.turn_spacing, "balanced");
        assert_eq!(parsed.components.chat_page.prose_density, "comfortable");
        assert_eq!(parsed.components.chat_page.assistant_surface_border, "inherit");
        assert_eq!(parsed.components.chat_page.assistant_surface_bg, "inherit");
        assert_eq!(parsed.components.chat_page.assistant_surface_radius, "inherit");
        assert_eq!(parsed.components.chat_page.user_bubble_border, "inherit");
        assert_eq!(parsed.components.chat_page.user_bubble_bg, "inherit");
        assert_eq!(parsed.components.chat_page.chain_radius_style, "inherit");
        assert_eq!(parsed.components.chat_page.chain_padding_style, "balanced");
        assert!(parsed.components.chat_page.chain_collapse_on_complete);
        assert_eq!(parsed.components.chat_page.split_cards_layout, "stacked");
        assert_eq!(parsed.components.chat_page.element_border_style, "inherit");
        assert_eq!(parsed.components.chat_page.element_bg_style, "inherit");
        assert!(!parsed.components.chat_page.code_wrap_lines);
        assert_eq!(parsed.components.composer.shell_border_style, "inherit");
        assert_eq!(parsed.components.composer.shell_bg_style, "inherit");
        assert_eq!(parsed.components.composer.shell_radius_style, "inherit");
        assert_eq!(parsed.components.left_menubar.sidebar_border_style, "inherit");
        assert_eq!(parsed.components.left_menubar.sidebar_bg_style, "inherit");
        assert_eq!(parsed.components.left_menubar.collapsed_rail_style, "floating_pill");
        assert!(!parsed.components.left_menubar.show_chat_timestamps);
        assert_eq!(parsed.components.right_menubar.dock_border_style, "inherit");
        assert_eq!(parsed.components.right_menubar.dock_bg_style, "inherit");
        assert_eq!(parsed.components.knowledge_graph.graph_style, "universe");
        assert_eq!(parsed.components.knowledge_graph.label_mode, "hover_connected");
        assert_eq!(parsed.components.knowledge_graph.default_layout, "clusters");
        assert_eq!(parsed.components.knowledge_graph.size_metric, "uniform");
        assert_eq!(parsed.components.knowledge_graph.hud_style, "minimal_strip");
        assert!(parsed.components.knowledge_graph.show_community_hulls);
        assert!(parsed.components.knowledge_graph.show_arrows);
        assert!(parsed.components.knowledge_graph.show_labels);
        assert_eq!(parsed.components.chat_page.chatcn_mode, "interleaved");
        assert_eq!(parsed.components.chat_page.chatcn_message_layout, "auto");
        assert_eq!(parsed.components.chat_page.chatcn_reasoning_variant, "inline");
        assert_eq!(parsed.components.chat_page.chatcn_reasoning_live_visibility, "auto_collapse");
        assert_eq!(parsed.components.chat_page.chatcn_send_button_icon, "arrow_up");
        assert_eq!(parsed.components.chat_page.composer_focus_color, "custom");
        assert_eq!(parsed.components.chat_page.composer_focus_custom_color.as_deref(), Some("#ea5829"));
        assert_eq!(parsed.components.chat_page.composer_focus_speed, "normal");
        assert!(parsed.components.chat_page.composer_focus_gradient);
        assert!(parsed.components.chat_page.composer_focus_glow);
        assert_eq!(parsed.components.chat_page.composer_backdrop_shadow_density, 100);
        assert_eq!(parsed.components.chat_page.composer_backdrop_top_height_px, 22);
        assert_eq!(parsed.components.chat_page.chat_scroll_indicator, "heroui_scroll_shadow");
        assert_eq!(parsed.components.chat_page.chatcn_tool_variant, "inline_aui_merged");
        assert_eq!(parsed.components.chat_page.chatcn_thinking_variant, "label");
        assert_eq!(parsed.components.chat_page.chatcn_run_status_variant, "beui_reasoning_cascade");
        assert_eq!(parsed.components.chat_page.chatcn_composer_variant, "fabrickit_textarea");
        assert!(parsed.components.chat_page.chatcn_streaming_cadence);
        assert!(parsed.components.chat_page.chatcn_streaming_caret);

        let default_ui = UiCustomization::default();
        assert_eq!(default_ui.preset_id, "warm_terracotta");
        assert_eq!(default_ui.colors.background, "#0e0c0a");
        assert_eq!(default_ui.colors.accent, "#d95b26");
        assert_eq!(default_ui.typography.ui_font, "obel_mono");
        assert_eq!(default_ui.icons.pack, IconPack::Itshover);
        assert!(!default_ui.components.chat_page.component_chrome.is_empty());
    }

    #[test]
    fn all_theme_families_define_distinct_dark_and_light_swatches() {
        let is_hex = |s: &str| {
            s.len() == 7
                && s.starts_with('#')
                && s[1..].bytes().all(|b| b.is_ascii_hexdigit())
        };
        let mut seen = std::collections::HashSet::new();
        assert_eq!(THEME_FAMILIES.len(), 19);

        for family in THEME_FAMILIES {
            assert!(seen.insert(family.id), "duplicate theme id: {}", family.id);
            assert!(!family.label.is_empty());
            for swatch in [family.dark, family.light] {
                for color in [
                    swatch.bg,
                    swatch.surface,
                    swatch.card,
                    swatch.border,
                    swatch.fg,
                    swatch.muted,
                    swatch.primary,
                    swatch.primary_fg,
                ] {
                    assert!(is_hex(color), "invalid hex {color} in {}", family.id);
                }
            }
            assert_ne!(family.dark.bg, family.light.bg, "dark/light bg match in {}", family.id);
            let dark_ui = UiCustomization::preset_with_mode(family.id, Some(ThemeMode::Dark));
            let light_ui = UiCustomization::preset_with_mode(family.id, Some(ThemeMode::Light));
            assert_eq!(dark_ui.preset_id, family.id);
            assert_eq!(light_ui.preset_id, family.id);
            assert_eq!(dark_ui.colors.background, family.dark.bg);
            assert_eq!(light_ui.colors.background, family.light.bg);
        }

        for expected in [
            "tokyo_night",
            "aura_theme",
            "dobri_next",
            "deepdark_material",
            "lunar_pink",
            "light_pink",
            "spirited_away",
            "celestial",
            "vesper",
            "houston",
            "ubuntu_vscode",
        ] {
            assert!(seen.contains(expected), "missing theme family: {expected}");
        }
    }

    #[test]
    fn css_vars_unify_primary_and_accent_tokens() {
        let mut ui = UiCustomization::preset("zenko_vermilion");
        ui.colors.primary = "#f59e0b".into();
        ui.colors.accent = "#ea5829".into();
        let css = ui.to_css_vars();
        assert!(css.contains("--primary:#ea5829;"));
        assert!(css.contains("--accent:#ea5829;"));
    }
}
