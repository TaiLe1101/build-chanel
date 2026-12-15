use eframe::egui::{self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, Margin, RichText, Stroke, Visuals};

use crate::app_settings::{LAYOUT_CONFIG, MUI_DARK};
use crate::models::{AutomationState, EpisodeStatus, LogLevel};

// Material UI (MUI) Dark Mode Palette — Single Source of Truth in `src/app_settings.rs`
pub const BG_DARK: Color32 = MUI_DARK.background_default; // #121212 background.default
pub const BG_PANEL: Color32 = MUI_DARK.background_panel; // #181818 Side panels
pub const BG_CARD: Color32 = MUI_DARK.background_paper; // #1E1E1E background.paper
pub const BG_CARD_ELEVATED: Color32 = MUI_DARK.surface_dp4; // #272727 Elevated surface 4dp
pub const BG_HOVER: Color32 = MUI_DARK.action_hover; // #2A2A2A action.hover
pub const BG_INPUT: Color32 = MUI_DARK.input_bg; // #1B1B1B Dark input / console well

pub const BORDER: Color32 = MUI_DARK.divider; // #2E2E2E divider
pub const BORDER_INPUT: Color32 = MUI_DARK.input_border; // #383838 Input & control border
pub const BORDER_ACTIVE: Color32 = MUI_DARK.primary_main; // #90CAF9 Active / Focus border

pub const TEXT_PRIMARY: Color32 = MUI_DARK.text_primary; // #FFFFFF text.primary
pub const TEXT_SECONDARY: Color32 = MUI_DARK.text_secondary; // #B3B3B3 text.secondary
pub const TEXT_MUTED: Color32 = MUI_DARK.text_disabled; // #757575 text.disabled
pub const TEXT_ON_ACCENT: Color32 = MUI_DARK.text_on_accent; // #0D1B2A Ink on light MUI accents

pub const ACCENT_PRIMARY: Color32 = MUI_DARK.primary_main; // #90CAF9 MUI Blue 200
pub const ACCENT_INDIGO: Color32 = MUI_DARK.primary_main; // #90CAF9 Alias for primary accent
pub const ACCENT_YOUTUBE: Color32 = MUI_DARK.error_main; // #F44336 MUI Red 500
pub const ACCENT_EMERALD: Color32 = MUI_DARK.success_main; // #66BB6A MUI Green 400
pub const ACCENT_AMBER: Color32 = MUI_DARK.warning_main; // #FFA726 MUI Orange 400
pub const ACCENT_ROSE: Color32 = MUI_DARK.error_light; // #E57373 MUI Red 300
pub const ACCENT_SKY: Color32 = MUI_DARK.info_main; // #29B6F6 MUI Light Blue 400
pub const ACCENT_PURPLE: Color32 = MUI_DARK.secondary_main; // #CE93D8 MUI Purple 200
pub const ACCENT_SLATE: Color32 = MUI_DARK.neutral_slate; // #616161 MUI Grey 700

/// Load Windows system fonts with full Vietnamese Unicode coverage + Phosphor icon fonts.
pub fn configure_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    // Proportional Vietnamese-capable system font
    let proportional_candidates = [
        r"C:\Windows\Fonts\segoeui.ttf",
        r"C:\Windows\Fonts\arial.ttf",
        r"C:\Windows\Fonts\tahoma.ttf",
    ];
    for path in proportional_candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert("vietnamese_sans".to_owned(), FontData::from_owned(bytes).into());
            if let Some(family) = fonts.families.get_mut(&FontFamily::Proportional) {
                family.insert(0, "vietnamese_sans".to_owned());
            }
            break;
        }
    }

    // Monospace Vietnamese-capable system font
    let mono_candidates = [
        r"C:\Windows\Fonts\consola.ttf",
        r"C:\Windows\Fonts\lucon.ttf",
        r"C:\Windows\Fonts\segoeui.ttf",
    ];
    for path in mono_candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert("vietnamese_mono".to_owned(), FontData::from_owned(bytes).into());
            if let Some(family) = fonts.families.get_mut(&FontFamily::Monospace) {
                family.insert(0, "vietnamese_mono".to_owned());
            }
            break;
        }
    }

    // Add Phosphor icon font once (Regular) and also register it as a fallback for Monospace
    // so Phosphor icons inside `.monospace()` labels (e.g. Live Log panel) render cleanly.
    egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Regular);
    if let Some(mono) = fonts.families.get_mut(&FontFamily::Monospace) {
        if !mono.iter().any(|name| name == "phosphor") {
            mono.push("phosphor".to_owned());
        }
    }

    ctx.set_fonts(fonts);
}

/// Apply Material UI (MUI) Dark Mode visual styling and spacing.
///
/// Locks both `Theme::Dark` and `Theme::Light` visuals to our dark palette and forces
/// `ThemePreference::Dark` so Windows OS Light Mode can never produce white inputs,
/// comboboxes, or checkboxes.
pub fn apply_theme(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Dark);
    ctx.options_mut(|opts| {
        opts.theme_preference = egui::ThemePreference::Dark;
    });

    let mut visuals = Visuals::dark();

    visuals.dark_mode = true;
    visuals.hyperlink_color = MUI_DARK.primary_main;
    visuals.warn_fg_color = MUI_DARK.warning_main;
    visuals.error_fg_color = MUI_DARK.error_main;

    visuals.panel_fill = MUI_DARK.background_default;
    visuals.window_fill = MUI_DARK.background_paper;
    visuals.extreme_bg_color = MUI_DARK.input_bg;
    visuals.faint_bg_color = MUI_DARK.surface_dp2;
    visuals.code_bg_color = MUI_DARK.input_bg;
    visuals.override_text_color = Some(MUI_DARK.text_primary);

    visuals.window_corner_radius = CornerRadius::same(LAYOUT_CONFIG.window_corner_radius);
    visuals.menu_corner_radius = CornerRadius::same(LAYOUT_CONFIG.menu_corner_radius);
    visuals.window_stroke = Stroke::new(1.0_f32, MUI_DARK.divider);

    visuals.selection.bg_fill = MUI_DARK.selection_bg;
    visuals.selection.stroke = Stroke::new(1.0_f32, MUI_DARK.primary_main);

    let widget_radius = CornerRadius::same(LAYOUT_CONFIG.widget_corner_radius);

    visuals.widgets.noninteractive.bg_fill = MUI_DARK.background_paper;
    visuals.widgets.noninteractive.weak_bg_fill = MUI_DARK.background_paper;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, MUI_DARK.divider);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, MUI_DARK.text_primary);
    visuals.widgets.noninteractive.corner_radius = widget_radius;

    visuals.widgets.inactive.bg_fill = MUI_DARK.surface_dp4;
    visuals.widgets.inactive.weak_bg_fill = MUI_DARK.surface_dp4;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, MUI_DARK.input_border);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, MUI_DARK.text_primary);
    visuals.widgets.inactive.corner_radius = widget_radius;

    visuals.widgets.hovered.bg_fill = MUI_DARK.surface_dp8;
    visuals.widgets.hovered.weak_bg_fill = MUI_DARK.surface_dp8;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, MUI_DARK.primary_main);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, MUI_DARK.text_primary);
    visuals.widgets.hovered.corner_radius = widget_radius;

    visuals.widgets.active.bg_fill = MUI_DARK.action_active;
    visuals.widgets.active.weak_bg_fill = MUI_DARK.action_active;
    visuals.widgets.active.bg_stroke = Stroke::new(1.5_f32, MUI_DARK.primary_main);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, MUI_DARK.text_primary);
    visuals.widgets.active.corner_radius = widget_radius;

    visuals.widgets.open.bg_fill = MUI_DARK.action_hover;
    visuals.widgets.open.weak_bg_fill = MUI_DARK.action_hover;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, MUI_DARK.primary_main);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, MUI_DARK.text_primary);
    visuals.widgets.open.corner_radius = widget_radius;

    visuals.interact_cursor = Some(egui::CursorIcon::PointingHand);

    // Lock BOTH Dark and Light theme slots so egui can never fall back to white light widgets.
    ctx.set_visuals_of(egui::Theme::Dark, visuals.clone());
    ctx.set_visuals_of(egui::Theme::Light, visuals.clone());
    ctx.set_visuals(visuals);

    ctx.all_styles_mut(|style| {
        style.interaction.selectable_labels = false;
        style.spacing.item_spacing = egui::Vec2::from(LAYOUT_CONFIG.item_spacing);
        style.spacing.button_padding = egui::Vec2::from(LAYOUT_CONFIG.button_padding);
        style.spacing.window_margin = Margin::same(LAYOUT_CONFIG.window_margin);
        style.spacing.indent = LAYOUT_CONFIG.indent;
    });
}

/// Extension helpers for consistent action cursors across all UI views.
pub trait ResponseCursorExt {
    /// Show `CursorIcon::PointingHand` when enabled & hovered, and `CursorIcon::NotAllowed`
    /// when disabled & hovered.
    fn with_action_cursor(self) -> Self;

    /// Show `CursorIcon::Text` when enabled & hovered, and `CursorIcon::NotAllowed`
    /// when disabled & hovered.
    fn with_text_cursor(self) -> Self;
}

impl ResponseCursorExt for egui::Response {
    fn with_action_cursor(self) -> Self {
        if self.enabled() {
            if self.hovered() {
                self.ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
        } else if self.contains_pointer() {
            self.ctx.set_cursor_icon(egui::CursorIcon::NotAllowed);
        }
        self
    }

    fn with_text_cursor(self) -> Self {
        if self.enabled() {
            if self.hovered() {
                self.ctx.set_cursor_icon(egui::CursorIcon::Text);
            }
        } else if self.contains_pointer() {
            self.ctx.set_cursor_icon(egui::CursorIcon::NotAllowed);
        }
        self
    }
}

pub fn card_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(BG_CARD)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .corner_radius(CornerRadius::same(LAYOUT_CONFIG.card_corner_radius))
        .inner_margin(Margin::same(14))
}

pub fn accent_card_frame(accent: Color32) -> egui::Frame {
    egui::Frame::new()
        .fill(BG_CARD)
        .stroke(Stroke::new(1.0_f32, accent.gamma_multiply(0.45)))
        .corner_radius(CornerRadius::same(LAYOUT_CONFIG.card_corner_radius))
        .inner_margin(Margin::same(14))
}

pub fn primary_button(text: impl Into<String>) -> egui::Button<'static> {
    egui::Button::new(
        RichText::new(text.into())
            .color(TEXT_ON_ACCENT)
            .strong(),
    )
    .fill(MUI_DARK.primary_main)
    .stroke(Stroke::new(1.0_f32, MUI_DARK.primary_dark))
    .corner_radius(CornerRadius::same(LAYOUT_CONFIG.button_corner_radius))
}

pub fn success_button(text: impl Into<String>) -> egui::Button<'static> {
    egui::Button::new(
        RichText::new(text.into())
            .color(TEXT_ON_ACCENT)
            .strong(),
    )
    .fill(MUI_DARK.success_main)
    .stroke(Stroke::new(1.0_f32, MUI_DARK.success_dark))
    .corner_radius(CornerRadius::same(LAYOUT_CONFIG.button_corner_radius))
}

pub fn danger_button(text: impl Into<String>) -> egui::Button<'static> {
    egui::Button::new(
        RichText::new(text.into())
            .color(TEXT_PRIMARY)
            .strong(),
    )
    .fill(MUI_DARK.error_main)
    .stroke(Stroke::new(1.0_f32, MUI_DARK.error_dark))
    .corner_radius(CornerRadius::same(LAYOUT_CONFIG.button_corner_radius))
}

pub fn secondary_button(text: impl Into<String>) -> egui::Button<'static> {
    egui::Button::new(RichText::new(text.into()).color(TEXT_PRIMARY))
        .fill(BG_CARD_ELEVATED)
        .stroke(Stroke::new(1.0_f32, BORDER_INPUT))
        .corner_radius(CornerRadius::same(LAYOUT_CONFIG.button_corner_radius))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionButtonKind {
    Primary,
    Secondary,
    Success,
    Danger,
    CompactSky,
    CompactNeutral,
}

/// Renders an action button that automatically switches to a disabled, animated spinner
/// state while `loading` is `true` so the user gets immediate visual feedback and cannot
/// accidentally double-click.
pub fn loading_button(
    ui: &mut egui::Ui,
    enabled: bool,
    loading: bool,
    label: impl Into<String>,
    loading_label: &str,
    kind: ActionButtonKind,
) -> egui::Response {
    if loading {
        let (accent, font_size, radius, margin) = match kind {
            ActionButtonKind::Primary => (
                MUI_DARK.primary_main,
                12.5_f32,
                LAYOUT_CONFIG.button_corner_radius,
                Margin::symmetric(10, 4),
            ),
            ActionButtonKind::Success => (
                MUI_DARK.success_main,
                12.5_f32,
                LAYOUT_CONFIG.button_corner_radius,
                Margin::symmetric(10, 4),
            ),
            ActionButtonKind::Danger => (
                MUI_DARK.error_main,
                12.5_f32,
                LAYOUT_CONFIG.button_corner_radius,
                Margin::symmetric(10, 4),
            ),
            ActionButtonKind::Secondary => (
                ACCENT_SKY,
                12.5_f32,
                LAYOUT_CONFIG.button_corner_radius,
                Margin::symmetric(10, 4),
            ),
            ActionButtonKind::CompactSky => (ACCENT_SKY, 11.0_f32, 5, Margin::symmetric(7, 3)),
            ActionButtonKind::CompactNeutral => {
                (TEXT_SECONDARY, 11.0_f32, 5, Margin::symmetric(7, 3))
            }
        };

        let inner = egui::Frame::new()
            .fill(BG_CARD_ELEVATED)
            .stroke(Stroke::new(1.0_f32, accent.gamma_multiply(0.55)))
            .corner_radius(CornerRadius::same(radius))
            .inner_margin(margin)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    ui.add(egui::Spinner::new().size(font_size).color(accent));
                    ui.label(
                        RichText::new(loading_label)
                            .size(font_size)
                            .color(TEXT_SECONDARY),
                    );
                });
            });
        let resp = inner.response;
        if resp.contains_pointer() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Progress);
        }
        return resp;
    }

    let text = label.into();
    let btn = match kind {
        ActionButtonKind::Primary => primary_button(text),
        ActionButtonKind::Secondary => secondary_button(text),
        ActionButtonKind::Success => success_button(text),
        ActionButtonKind::Danger => danger_button(text),
        ActionButtonKind::CompactSky => {
            egui::Button::new(RichText::new(text).size(11.0).color(ACCENT_SKY))
                .fill(BG_CARD)
                .stroke(Stroke::new(1.0_f32, ACCENT_SKY.gamma_multiply(0.45)))
                .corner_radius(CornerRadius::same(5))
        }
        ActionButtonKind::CompactNeutral => {
            egui::Button::new(RichText::new(text).size(11.0).color(TEXT_PRIMARY))
                .fill(BG_CARD)
                .stroke(Stroke::new(1.0_f32, BORDER))
                .corner_radius(CornerRadius::same(5))
        }
    };
    ui.add_enabled(enabled, btn).with_action_cursor()
}

pub fn status_pill(ui: &mut egui::Ui, label: &str, color: Color32) {
    let bg = color.gamma_multiply(0.18);
    let stroke = color.gamma_multiply(0.55);
    egui::Frame::new()
        .fill(bg)
        .stroke(Stroke::new(1.0_f32, stroke))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::symmetric(8, 2))
        .show(ui, |ui| {
            ui.add(
                egui::Label::new(RichText::new(label).size(11.5).strong().color(color)).extend(),
            );
        });
}

/// Renders a single horizontal row where right-aligned widgets are allocated FIRST,
/// and the left-aligned content receives only the remaining width — preventing
/// `Layout::right_to_left` from ever painting over left-aligned text.
pub fn horizontal_split_row(
    ui: &mut egui::Ui,
    add_right: impl FnOnce(&mut egui::Ui),
    add_left: impl FnOnce(&mut egui::Ui),
) {
    ui.horizontal(|ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            add_right(ui);
            let remaining = ui.available_width().max(0.0);
            ui.allocate_ui_with_layout(
                egui::vec2(remaining, 0.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.set_max_width(remaining);
                    add_left(ui);
                },
            );
        });
    });
}

pub fn episode_status_color(status: EpisodeStatus) -> Color32 {
    match status {
        EpisodeStatus::Planned => TEXT_SECONDARY,
        EpisodeStatus::GeneratingScript => ACCENT_SKY,
        EpisodeStatus::GeneratingAudio => ACCENT_INDIGO,
        EpisodeStatus::RenderingVideo => ACCENT_AMBER,
        EpisodeStatus::VideoReady => ACCENT_SKY,
        EpisodeStatus::Uploading => ACCENT_PURPLE,
        EpisodeStatus::Published => ACCENT_EMERALD,
        EpisodeStatus::Failed => ACCENT_ROSE,
    }
}

pub fn episode_status_vi(status: EpisodeStatus) -> &'static str {
    match status {
        EpisodeStatus::Planned => "Chờ chạy",
        EpisodeStatus::GeneratingScript => "Viết kịch bản",
        EpisodeStatus::GeneratingAudio => "Tạo giọng đọc",
        EpisodeStatus::RenderingVideo => "Render video",
        EpisodeStatus::VideoReady => "Đã tạo video",
        EpisodeStatus::Uploading => "Đang tải lên",
        EpisodeStatus::Published => "Đã đăng",
        EpisodeStatus::Failed => "Lỗi",
    }
}

pub fn automation_state_color(state: &AutomationState) -> Color32 {
    match state {
        AutomationState::Idle => TEXT_SECONDARY,
        AutomationState::GeneratingPlan => ACCENT_INDIGO,
        AutomationState::Running => ACCENT_EMERALD,
        AutomationState::Paused => ACCENT_AMBER,
        AutomationState::Completed => ACCENT_SKY,
        AutomationState::Error(_) => ACCENT_ROSE,
    }
}

pub fn automation_state_vi(state: &AutomationState) -> &'static str {
    match state {
        AutomationState::Idle => "Sẵn sàng",
        AutomationState::GeneratingPlan => "Đang tạo kế hoạch",
        AutomationState::Running => "Đang chạy tự động",
        AutomationState::Paused => "Tạm dừng",
        AutomationState::Completed => "Hoàn thành",
        AutomationState::Error(_) => "Gặp lỗi",
    }
}

pub fn log_level_style(level: LogLevel) -> (&'static str, Color32) {
    match level {
        LogLevel::Info => (egui_phosphor::regular::INFO, ACCENT_SKY),
        LogLevel::Step => (egui_phosphor::regular::ARROW_CIRCLE_RIGHT, ACCENT_INDIGO),
        LogLevel::Success => (egui_phosphor::regular::CHECK_CIRCLE, ACCENT_EMERALD),
        LogLevel::Warning => (egui_phosphor::regular::WARNING, ACCENT_AMBER),
        LogLevel::Error => (egui_phosphor::regular::X_CIRCLE, ACCENT_ROSE),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn is_dark_color(c: Color32) -> bool {
        // Perceived luminance below 80/255 ensures dark background (never white/light).
        let luma = (0.299 * c.r() as f32) + (0.587 * c.g() as f32) + (0.114 * c.b() as f32);
        luma < 80.0
    }

    #[test]
    fn mui_dark_palette_tokens_match_app_settings() {
        assert_eq!(BG_DARK, MUI_DARK.background_default);
        assert_eq!(BG_DARK, Color32::from_rgb(0x12, 0x12, 0x12));
        assert_eq!(BG_CARD, MUI_DARK.background_paper);
        assert_eq!(BG_CARD, Color32::from_rgb(0x1E, 0x1E, 0x1E));
        assert_eq!(BG_INPUT, MUI_DARK.input_bg);
        assert_eq!(BORDER, MUI_DARK.divider);
        assert_eq!(TEXT_PRIMARY, MUI_DARK.text_primary);
        assert_eq!(ACCENT_PRIMARY, MUI_DARK.primary_main);
        assert_eq!(ACCENT_PRIMARY, Color32::from_rgb(0x90, 0xCA, 0xF9));
        assert_eq!(ACCENT_PURPLE, MUI_DARK.secondary_main);
        assert_eq!(ACCENT_EMERALD, MUI_DARK.success_main);
        assert_eq!(ACCENT_AMBER, MUI_DARK.warning_main);
        assert_eq!(ACCENT_YOUTUBE, MUI_DARK.error_main);
        assert_eq!(ACCENT_SKY, MUI_DARK.info_main);
    }

    #[test]
    fn apply_theme_enforces_dark_inputs_and_widgets_for_both_themes() {
        let ctx = egui::Context::default();
        apply_theme(&ctx);

        assert_eq!(ctx.theme(), egui::Theme::Dark);
        for theme_slot in [egui::Theme::Dark, egui::Theme::Light] {
            let style = ctx.style_of(theme_slot);
            let v = &style.visuals;
            assert!(v.dark_mode);
            assert_eq!(v.panel_fill, MUI_DARK.background_default);
            assert_eq!(v.window_fill, MUI_DARK.background_paper);
            assert_eq!(v.extreme_bg_color, MUI_DARK.input_bg);
            assert!(
                is_dark_color(v.extreme_bg_color),
                "TextEdit / extreme_bg_color must stay dark"
            );
            assert_eq!(v.widgets.inactive.bg_fill, MUI_DARK.surface_dp4);
            assert!(
                is_dark_color(v.widgets.inactive.bg_fill),
                "ComboBox / Checkbox inactive bg_fill must stay dark"
            );
            assert!(
                is_dark_color(v.widgets.hovered.bg_fill),
                "Hovered widget bg_fill must stay dark"
            );
            assert!(
                is_dark_color(v.widgets.open.bg_fill),
                "Open widget bg_fill must stay dark"
            );
            assert!(!style.interaction.selectable_labels);
        }
    }
}
