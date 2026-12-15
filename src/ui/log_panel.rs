use eframe::egui::{self, CornerRadius, Margin, RichText, Stroke};

use crate::logger::LogBuffer;
use crate::models::{LogEntry, LogLevel, PipelineProgress};
use crate::ui::theme::{self, ResponseCursorExt};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LogFilter {
    #[default]
    All,
    Step,
    Success,
    Warning,
    Error,
}

impl LogFilter {
    fn label(self) -> &'static str {
        match self {
            LogFilter::All => "All",
            LogFilter::Step => "Step",
            LogFilter::Success => "Success",
            LogFilter::Warning => "Warn",
            LogFilter::Error => "Error",
        }
    }

    fn matches(self, level: LogLevel) -> bool {
        match self {
            LogFilter::All => true,
            LogFilter::Step => level == LogLevel::Step,
            LogFilter::Success => level == LogLevel::Success,
            LogFilter::Warning => level == LogLevel::Warning,
            LogFilter::Error => level == LogLevel::Error,
        }
    }
}

pub struct LogPanelState {
    pub filter: LogFilter,
    pub search: String,
    pub auto_scroll: bool,
}

impl Default for LogPanelState {
    fn default() -> Self {
        Self {
            filter: LogFilter::All,
            search: String::new(),
            auto_scroll: true,
        }
    }
}

pub fn render_log_panel(
    ctx: &egui::Context,
    show_log_panel: &mut bool,
    state: &mut LogPanelState,
    progress: &PipelineProgress,
    log_buffer: &LogBuffer,
) {
    let entries = log_buffer.entries();
    let total_count = entries.len();
    let layout = crate::app_settings::LAYOUT_CONFIG;

    if !*show_log_panel {
        render_collapsed_log_rail(
            ctx,
            show_log_panel,
            progress,
            &entries,
            total_count,
            layout.log_panel_collapsed_width,
        );
        return;
    }

    egui::SidePanel::right("live_log_panel")
        .resizable(true)
        .default_width(layout.log_panel_default_width)
        .min_width(layout.log_panel_min_width)
        .max_width(layout.log_panel_max_width)
        .frame(
            egui::Frame::new()
                .fill(theme::BG_PANEL)
                .stroke(Stroke::new(1.0_f32, theme::BORDER))
                .inner_margin(Margin::same(12)),
        )
        .show(ctx, |ui| {
            // Header (collapse button + line count right-first so title never collides)
            theme::horizontal_split_row(
                ui,
                |ui| {
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(egui_phosphor::regular::CARET_DOUBLE_RIGHT)
                                    .size(14.0)
                                    .color(theme::TEXT_SECONDARY),
                            )
                            .fill(theme::BG_CARD_ELEVATED)
                            .stroke(Stroke::new(1.0_f32, theme::BORDER_INPUT))
                            .corner_radius(CornerRadius::same(6))
                            .min_size(egui::vec2(26.0, 24.0)),
                        )
                        .with_action_cursor()
                        .on_hover_text("Thu gọn Nhật ký")
                        .clicked()
                    {
                        *show_log_panel = false;
                    }
                    theme::status_pill(ui, &format!("{total_count} dòng"), theme::TEXT_SECONDARY);
                },
                |ui| {
                    ui.add(
                        egui::Label::new(
                            RichText::new(format!(
                                "{} Nhật ký tự động (Live Log)",
                                egui_phosphor::regular::TERMINAL_WINDOW
                            ))
                            .size(15.0)
                            .strong()
                            .color(theme::TEXT_PRIMARY),
                        )
                        .truncate(),
                    );
                },
            );

            ui.add_space(8.0);

            // Active Step Banner
            let state_color = theme::automation_state_color(&progress.state);
            egui::Frame::new()
                .fill(theme::BG_CARD)
                .stroke(Stroke::new(1.0_f32, state_color.gamma_multiply(0.45)))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::same(10))
                .show(ui, |ui| {
                    theme::horizontal_split_row(
                        ui,
                        |ui| {
                            if let Some(ep_idx) = progress.current_episode_index {
                                theme::status_pill(
                                    ui,
                                    &format!("Tập #{ep_idx}"),
                                    theme::ACCENT_INDIGO,
                                );
                            }
                        },
                        |ui| {
                            if progress.state.is_busy() {
                                ui.add(egui::Spinner::new().size(15.0).color(state_color));
                            } else {
                                ui.label(
                                    RichText::new(egui_phosphor::fill::CIRCLE)
                                        .size(10.0)
                                        .color(state_color),
                                );
                            }
                            ui.add(
                                egui::Label::new(
                                    RichText::new(theme::automation_state_vi(&progress.state))
                                        .strong()
                                        .color(state_color),
                                )
                                .truncate(),
                            );
                        },
                    );

                    ui.add_space(4.0);
                    ui.add(
                        egui::Label::new(
                            RichText::new(&progress.current_step)
                                .size(12.5)
                                .color(theme::TEXT_PRIMARY),
                        )
                        .wrap(),
                    );
                    ui.add_space(6.0);

                    let pct = progress.step_progress.clamp(0.0, 1.0);
                    let bar = egui::ProgressBar::new(pct)
                        .desired_height(6.0)
                        .fill(state_color)
                        .animate(progress.state.is_busy());
                    ui.add(bar);
                });

            ui.add_space(8.0);

            // Filter Chips
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                for filter in [
                    LogFilter::All,
                    LogFilter::Step,
                    LogFilter::Success,
                    LogFilter::Warning,
                    LogFilter::Error,
                ] {
                    let selected = state.filter == filter;
                    let fill = if selected {
                        theme::ACCENT_INDIGO
                    } else {
                        theme::BG_CARD_ELEVATED
                    };
                    let text_color = if selected {
                        theme::TEXT_ON_ACCENT
                    } else {
                        theme::TEXT_SECONDARY
                    };
                    let mut text = RichText::new(filter.label()).size(11.5).color(text_color);
                    if selected {
                        text = text.strong();
                    }
                    let btn = egui::Button::new(text)
                        .fill(fill)
                        .corner_radius(CornerRadius::same(12));
                    if ui.add(btn).with_action_cursor().clicked() {
                        state.filter = filter;
                    }
                }
            });

            ui.add_space(6.0);

            // Search + Auto-scroll + Clear toolbar (reserve right controls first so "Xóa log" never clips)
            let search_hint = format!(
                "{} Tìm trong nhật ký...",
                egui_phosphor::regular::MAGNIFYING_GLASS
            );
            if ui.available_width() >= 310.0 {
                theme::horizontal_split_row(
                    ui,
                    |ui| {
                        if ui
                            .add(theme::secondary_button(format!(
                                "{} Xóa log",
                                egui_phosphor::regular::TRASH
                            )))
                            .with_action_cursor()
                            .clicked()
                        {
                            log_buffer.clear();
                        }
                        ui.checkbox(&mut state.auto_scroll, "Auto-scroll")
                            .with_action_cursor();
                    },
                    |ui| {
                        let w = ui.available_width().max(80.0);
                        ui.add(
                            egui::TextEdit::singleline(&mut state.search)
                                .hint_text(&search_hint)
                                .desired_width(w),
                        )
                        .with_text_cursor();
                    },
                );
            } else {
                ui.add(
                    egui::TextEdit::singleline(&mut state.search)
                        .hint_text(&search_hint)
                        .desired_width(ui.available_width()),
                )
                .with_text_cursor();
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.checkbox(&mut state.auto_scroll, "Auto-scroll")
                        .with_action_cursor();
                    if ui
                        .add(theme::secondary_button(format!(
                            "{} Xóa log",
                            egui_phosphor::regular::TRASH
                        )))
                        .with_action_cursor()
                        .clicked()
                    {
                        log_buffer.clear();
                    }
                });
            }

            ui.add_space(8.0);
            ui.separator();
            ui.add_space(4.0);

            // Log stream
            let search_lower = state.search.trim().to_lowercase();
            let filtered: Vec<_> = entries
                .into_iter()
                .filter(|e| state.filter.matches(e.level))
                .filter(|e| {
                    if search_lower.is_empty() {
                        true
                    } else {
                        e.message.to_lowercase().contains(&search_lower)
                            || e.stage.to_lowercase().contains(&search_lower)
                            || e.timestamp.to_lowercase().contains(&search_lower)
                    }
                })
                .collect();

            egui::Frame::new()
                .fill(theme::BG_INPUT)
                .stroke(Stroke::new(1.0_f32, theme::BORDER))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::same(8))
                .show(ui, |ui| {
                    ui.set_min_size(ui.available_size());
                    egui::ScrollArea::vertical()
                        .id_salt("live_log_scroll")
                        .auto_shrink([false, false])
                        .stick_to_bottom(state.auto_scroll)
                        .show(ui, |ui| {
                            if filtered.is_empty() {
                                ui.add_space(24.0);
                                ui.vertical_centered(|ui| {
                                    ui.label(
                                        RichText::new(egui_phosphor::regular::CLIPBOARD_TEXT)
                                            .size(28.0)
                                            .color(theme::TEXT_MUTED),
                                    );
                                    ui.add_space(6.0);
                                    ui.label(
                                        RichText::new("Chưa có nhật ký phù hợp bộ lọc.")
                                            .color(theme::TEXT_MUTED)
                                            .size(12.5),
                                    );
                                });
                                return;
                            }

                            for entry in &filtered {
                                let (icon, color) = theme::log_level_style(entry.level);
                                egui::Frame::new()
                                    .fill(theme::BG_CARD.gamma_multiply(0.55))
                                    .corner_radius(CornerRadius::same(6))
                                    .inner_margin(Margin::symmetric(8, 5))
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        ui.horizontal_wrapped(|ui| {
                                            ui.spacing_mut().item_spacing.x = 5.0;
                                            ui.label(
                                                RichText::new(&entry.timestamp)
                                                    .monospace()
                                                    .size(11.0)
                                                    .color(theme::TEXT_MUTED),
                                            );
                                            ui.label(
                                                RichText::new(format!(
                                                    "{icon} {}",
                                                    entry.level.label()
                                                ))
                                                .monospace()
                                                .size(11.0)
                                                .strong()
                                                .color(color),
                                            );
                                            if !entry.stage.is_empty() {
                                                ui.label(
                                                    RichText::new(format!("[{}]", entry.stage))
                                                        .monospace()
                                                        .size(11.0)
                                                        .color(theme::ACCENT_SKY),
                                                );
                                            }
                                        });
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(&entry.message)
                                                    .monospace()
                                                    .size(11.5)
                                                    .color(theme::TEXT_PRIMARY),
                                            )
                                            .wrap()
                                            .selectable(true),
                                        );
                                    });
                                ui.add_space(4.0);
                            }
                        });
                });
        });
}

fn render_collapsed_log_rail(
    ctx: &egui::Context,
    show_log_panel: &mut bool,
    progress: &PipelineProgress,
    entries: &[LogEntry],
    total_count: usize,
    rail_width: f32,
) {
    let state_color = theme::automation_state_color(&progress.state);
    let state_label = theme::automation_state_vi(&progress.state);
    let error_count = entries
        .iter()
        .filter(|e| e.level == LogLevel::Error)
        .count();

    egui::SidePanel::right("live_log_collapsed_rail")
        .resizable(false)
        .exact_width(rail_width)
        .frame(
            egui::Frame::new()
                .fill(theme::BG_PANEL)
                .stroke(Stroke::new(1.0_f32, theme::BORDER))
                .inner_margin(Margin::symmetric(4, 10)),
        )
        .show(ctx, |ui| {
            ui.vertical_centered(|ui| {
                // Expand Live Log button
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new(egui_phosphor::regular::CARET_DOUBLE_LEFT)
                                .size(15.0)
                                .color(theme::ACCENT_PRIMARY),
                        )
                        .fill(theme::BG_CARD_ELEVATED)
                        .stroke(Stroke::new(1.0_f32, theme::BORDER_INPUT))
                        .corner_radius(CornerRadius::same(6))
                        .min_size(egui::vec2(28.0, 28.0)),
                    )
                    .with_action_cursor()
                    .on_hover_text("Mở Nhật ký tự động (Live Log)")
                    .clicked()
                {
                    *show_log_panel = true;
                }

                ui.add_space(12.0);

                // Compact automation status indicator
                if progress.state.is_busy() {
                    ui.add(egui::Spinner::new().size(15.0).color(state_color))
                        .on_hover_text(format!("Trạng thái: {state_label}"));
                } else {
                    let dot_color = if error_count > 0 && matches!(progress.state, crate::models::AutomationState::Idle) {
                        theme::ACCENT_ROSE
                    } else {
                        state_color
                    };
                    ui.label(
                        RichText::new(egui_phosphor::fill::CIRCLE)
                            .size(10.0)
                            .color(dot_color),
                    )
                    .on_hover_text(format!("Trạng thái: {state_label}"));
                }

                ui.add_space(10.0);

                // Terminal icon
                ui.label(
                    RichText::new(egui_phosphor::regular::TERMINAL_WINDOW)
                        .size(16.0)
                        .color(theme::TEXT_MUTED),
                )
                .on_hover_text("Nhật ký tự động (Live Log)");

                ui.add_space(6.0);

                // Compact log count badge (click to expand)
                let count_label = if total_count > 99 {
                    "99+".to_string()
                } else {
                    total_count.to_string()
                };
                let badge_color = if error_count > 0 {
                    theme::ACCENT_ROSE
                } else {
                    theme::TEXT_SECONDARY
                };
                let badge_tooltip = if error_count > 0 {
                    format!("Nhật ký: {total_count} dòng ({error_count} lỗi) — Nhấn để mở")
                } else {
                    format!("Nhật ký: {total_count} dòng — Nhấn để mở")
                };

                let badge_btn = egui::Button::new(
                    RichText::new(&count_label)
                        .size(10.5)
                        .strong()
                        .color(badge_color),
                )
                .fill(badge_color.gamma_multiply(0.18))
                .stroke(Stroke::new(1.0_f32, badge_color.gamma_multiply(0.55)))
                .corner_radius(CornerRadius::same(10))
                .min_size(egui::vec2(28.0, 22.0));

                if ui
                    .add(badge_btn)
                    .with_action_cursor()
                    .on_hover_text(badge_tooltip)
                    .clicked()
                {
                    *show_log_panel = true;
                }
            });
        });
}
