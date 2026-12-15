//! Central UI & Material UI (MUI) Dark Mode configuration for Auto YouTube Studio.
//!
//! This module is the single source of truth for:
//! - The official Material UI (MUI) Dark Mode color palette (`MUI_DARK`)
//! - Window startup configuration (`WINDOW_CONFIG`)
//! - Core layout & spacing metrics (`LAYOUT_CONFIG`)
//!
//! All UI modules (`src/ui/*` and `src/app.rs`) consume these tokens via `crate::ui::theme`
//! so the application maintains a strict, consistent Dark Mode appearance regardless of the
//! host operating system's Light/Dark theme preference.

use eframe::egui::Color32;

/// Official Material UI (MUI) Dark Mode color palette tokens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MuiDarkPalette {
    // -------------------------------------------------------------------------
    // Backgrounds & Surfaces (Material Elevation)
    // -------------------------------------------------------------------------
    /// `background.default` — `#121212` (Main app canvas)
    pub background_default: Color32,
    /// Side panel / navigation rail surface — `#181818`
    pub background_panel: Color32,
    /// `background.paper` — `#1E1E1E` (Card & dialog surface)
    pub background_paper: Color32,
    /// Elevated surface 2dp — `#222222`
    pub surface_dp2: Color32,
    /// Elevated surface 4dp — `#272727`
    pub surface_dp4: Color32,
    /// Elevated surface 8dp — `#2E2E2E`
    pub surface_dp8: Color32,
    /// Dark input / console well background — `#1B1B1B`
    pub input_bg: Color32,
    /// Subtle input & control border — `#383838`
    pub input_border: Color32,
    /// `divider` (`rgba(255, 255, 255, 0.12)` on `#121212`) — `#2E2E2E`
    pub divider: Color32,

    // -------------------------------------------------------------------------
    // Text
    // -------------------------------------------------------------------------
    /// `text.primary` — `#FFFFFF`
    pub text_primary: Color32,
    /// `text.secondary` (`rgba(255, 255, 255, 0.70)`) — `#B3B3B3`
    pub text_secondary: Color32,
    /// `text.disabled` (`rgba(255, 255, 255, 0.50)`) — `#757575`
    pub text_disabled: Color32,
    /// High-contrast dark ink on light MUI dark-mode buttons (`#90CAF9`, `#66BB6A`) — `#0D1B2A`
    pub text_on_accent: Color32,

    // -------------------------------------------------------------------------
    // Primary (MUI Blue 200 / 50 / 400)
    // -------------------------------------------------------------------------
    /// `primary.main` — `#90CAF9`
    pub primary_main: Color32,
    /// `primary.light` — `#E3F2FD`
    pub primary_light: Color32,
    /// `primary.dark` — `#42A5F5`
    pub primary_dark: Color32,

    // -------------------------------------------------------------------------
    // Secondary (MUI Purple 200 / 50 / 400)
    // -------------------------------------------------------------------------
    /// `secondary.main` — `#CE93D8`
    pub secondary_main: Color32,
    /// `secondary.light` — `#F3E5F5`
    pub secondary_light: Color32,
    /// `secondary.dark` — `#AB47BC`
    pub secondary_dark: Color32,

    // -------------------------------------------------------------------------
    // Semantic Status Colors
    // -------------------------------------------------------------------------
    /// `success.main` — `#66BB6A`
    pub success_main: Color32,
    /// `success.dark` — `#388E3C`
    pub success_dark: Color32,
    /// `warning.main` — `#FFA726`
    pub warning_main: Color32,
    /// `warning.dark` — `#F57C00`
    pub warning_dark: Color32,
    /// `error.main` — `#F44336`
    pub error_main: Color32,
    /// `error.light` — `#E57373`
    pub error_light: Color32,
    /// `error.dark` — `#D32F2F`
    pub error_dark: Color32,
    /// `info.main` — `#29B6F6`
    pub info_main: Color32,
    /// `info.dark` — `#0288D1`
    pub info_dark: Color32,

    // -------------------------------------------------------------------------
    // Action States & Neutrals
    // -------------------------------------------------------------------------
    /// `action.hover` surface — `#2A2A2A`
    pub action_hover: Color32,
    /// `action.selected` surface — `#243447`
    pub action_selected: Color32,
    /// `action.active` pressed surface — `#333333`
    pub action_active: Color32,
    /// `action.disabledBackground` — `#262626`
    pub action_disabled_bg: Color32,
    /// Text selection highlight (`primary.main` @ ~19% opacity)
    pub selection_bg: Color32,
    /// Neutral slate / MUI Grey 700 for neutral chart tracks & planned items — `#616161`
    pub neutral_slate: Color32,
}

/// Global Material UI (MUI) Dark Mode palette instance.
pub const MUI_DARK: MuiDarkPalette = MuiDarkPalette {
    // Backgrounds & Surfaces
    background_default: Color32::from_rgb(0x12, 0x12, 0x12), // #121212
    background_panel: Color32::from_rgb(0x18, 0x18, 0x18),   // #181818
    background_paper: Color32::from_rgb(0x1E, 0x1E, 0x1E),   // #1E1E1E
    surface_dp2: Color32::from_rgb(0x22, 0x22, 0x22),        // #222222
    surface_dp4: Color32::from_rgb(0x27, 0x27, 0x27),        // #272727
    surface_dp8: Color32::from_rgb(0x2E, 0x2E, 0x2E),        // #2E2E2E
    input_bg: Color32::from_rgb(0x1B, 0x1B, 0x1B),           // #1B1B1B
    input_border: Color32::from_rgb(0x38, 0x38, 0x38),       // #383838
    divider: Color32::from_rgb(0x2E, 0x2E, 0x2E),            // #2E2E2E

    // Text
    text_primary: Color32::from_rgb(0xFF, 0xFF, 0xFF),   // #FFFFFF
    text_secondary: Color32::from_rgb(0xB3, 0xB3, 0xB3), // #B3B3B3
    text_disabled: Color32::from_rgb(0x75, 0x75, 0x75),  // #757575
    text_on_accent: Color32::from_rgb(0x0D, 0x1B, 0x2A), // #0D1B2A

    // Primary (MUI Blue)
    primary_main: Color32::from_rgb(0x90, 0xCA, 0xF9),  // #90CAF9
    primary_light: Color32::from_rgb(0xE3, 0xF2, 0xFD), // #E3F2FD
    primary_dark: Color32::from_rgb(0x42, 0xA5, 0xF5),  // #42A5F5

    // Secondary (MUI Purple)
    secondary_main: Color32::from_rgb(0xCE, 0x93, 0xD8),  // #CE93D8
    secondary_light: Color32::from_rgb(0xF3, 0xE5, 0xF5), // #F3E5F5
    secondary_dark: Color32::from_rgb(0xAB, 0x47, 0xBC),  // #AB47BC

    // Semantic Status
    success_main: Color32::from_rgb(0x66, 0xBB, 0x6A), // #66BB6A
    success_dark: Color32::from_rgb(0x38, 0x8E, 0x3C), // #388E3C
    warning_main: Color32::from_rgb(0xFF, 0xA7, 0x26), // #FFA726
    warning_dark: Color32::from_rgb(0xF5, 0x7C, 0x00), // #F57C00
    error_main: Color32::from_rgb(0xF4, 0x43, 0x36),   // #F44336
    error_light: Color32::from_rgb(0xE5, 0x73, 0x73),  // #E57373
    error_dark: Color32::from_rgb(0xD3, 0x2F, 0x2F),   // #D32F2F
    info_main: Color32::from_rgb(0x29, 0xB6, 0xF6),    // #29B6F6
    info_dark: Color32::from_rgb(0x02, 0x88, 0xD1),    // #0288D1

    // Action States & Neutrals
    action_hover: Color32::from_rgb(0x2A, 0x2A, 0x2A),       // #2A2A2A
    action_selected: Color32::from_rgb(0x24, 0x34, 0x47),    // #243447
    action_active: Color32::from_rgb(0x33, 0x33, 0x33),      // #333333
    action_disabled_bg: Color32::from_rgb(0x26, 0x26, 0x26), // #262626
    selection_bg: Color32::from_rgba_premultiplied(0x1B, 0x26, 0x2F, 48),
    neutral_slate: Color32::from_rgb(0x61, 0x61, 0x61), // #616161
};

/// Native desktop window configuration.
#[derive(Debug, Clone, Copy)]
pub struct WindowConfig {
    pub title: &'static str,
    pub default_size: [f32; 2],
    pub min_size: [f32; 2],
    pub start_maximized: bool,
    pub decorations: bool,
}

pub const WINDOW_CONFIG: WindowConfig = WindowConfig {
    title: "Auto YouTube Studio — Tự động xây kênh YouTube",
    default_size: [1440.0, 860.0],
    min_size: [1024.0, 640.0],
    start_maximized: true,
    decorations: false,
};

/// Shared layout & spacing constants for the 3-pane Dark Studio UI.
#[derive(Debug, Clone, Copy)]
pub struct LayoutConfig {
    pub title_bar_height: f32,
    pub sidebar_width: f32,
    pub log_panel_default_width: f32,
    pub log_panel_min_width: f32,
    pub log_panel_max_width: f32,
    pub log_panel_collapsed_width: f32,
    pub window_corner_radius: u8,
    pub menu_corner_radius: u8,
    pub card_corner_radius: u8,
    pub widget_corner_radius: u8,
    pub button_corner_radius: u8,
    pub item_spacing: [f32; 2],
    pub button_padding: [f32; 2],
    pub window_margin: i8,
    pub indent: f32,
}

pub const LAYOUT_CONFIG: LayoutConfig = LayoutConfig {
    title_bar_height: 36.0,
    sidebar_width: 225.0,
    log_panel_default_width: 380.0,
    log_panel_min_width: 290.0,
    log_panel_max_width: 620.0,
    log_panel_collapsed_width: 40.0,
    window_corner_radius: 10,
    menu_corner_radius: 8,
    card_corner_radius: 10,
    widget_corner_radius: 6,
    button_corner_radius: 7,
    item_spacing: [8.0, 8.0],
    button_padding: [12.0, 6.0],
    window_margin: 12,
    indent: 16.0,
};
