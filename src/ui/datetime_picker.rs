use chrono::{Datelike, Duration, Local, NaiveDate};
use eframe::egui::{self, Color32, CornerRadius, RichText, Stroke};

use crate::models::{default_publish_time, normalize_hh_mm};
use crate::ui::theme::{self, ResponseCursorExt};

const WEEKDAY_HEADERS_VI: [&str; 7] = ["T2", "T3", "T4", "T5", "T6", "T7", "CN"];

/// Uniform control height (logical pixels) shared by `date_picker` and `time_picker`
/// so side-by-side date and time controls align on the exact same vertical center line.
pub const CONTROL_HEIGHT: f32 = 26.0;

/// Parse a `YYYY-MM-DD` string into `NaiveDate`.
pub fn parse_date(raw: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(raw.trim(), "%Y-%m-%d").ok()
}

/// Format a `NaiveDate` as `YYYY-MM-DD`.
pub fn format_date(date: NaiveDate) -> String {
    date.format("%Y-%m-%d").to_string()
}

/// Parse a `YYYY-MM-DD` string or fall back to today's local date.
pub fn parse_date_or_today(raw: &str) -> NaiveDate {
    parse_date(raw).unwrap_or_else(|| Local::now().date_naive())
}

/// Number of days in the given `(year, month)` where `month` is `1..=12`.
pub fn days_in_month(year: i32, month: u32) -> u32 {
    let clamped_month = month.clamp(1, 12);
    let Some(first) = NaiveDate::from_ymd_opt(year, clamped_month, 1) else {
        return 30;
    };
    let (next_year, next_month) = if clamped_month == 12 {
        (year + 1, 1)
    } else {
        (year, clamped_month + 1)
    };
    let Some(next_first) = NaiveDate::from_ymd_opt(next_year, next_month, 1) else {
        return 30;
    };
    (next_first - first).num_days().max(1) as u32
}

/// Step `(year, month)` by `delta` months (positive or negative), clamping year to `1970..=2100`.
pub fn step_month(year: i32, month: u32, delta: i32) -> (i32, u32) {
    let clamped_month = month.clamp(1, 12) as i32;
    let total = year * 12 + (clamped_month - 1) + delta;
    let new_year = total.div_euclid(12).clamp(1970, 2100);
    let new_month = (total.rem_euclid(12) + 1) as u32;
    (new_year, new_month)
}

/// Build a 7-column Monday-first calendar grid (`T2..CN`) for `(year, month)`.
/// Leading and trailing blank slots are `None`; days of the month are `Some(1..=days)`.
pub fn month_calendar_cells(year: i32, month: u32) -> Vec<Option<u32>> {
    let clamped_month = month.clamp(1, 12);
    let Some(first) = NaiveDate::from_ymd_opt(year, clamped_month, 1) else {
        return Vec::new();
    };
    let leading_blanks = first.weekday().num_days_from_monday() as usize;
    let total_days = days_in_month(year, clamped_month);

    let mut cells = Vec::with_capacity(leading_blanks + total_days as usize + 6);
    cells.resize(leading_blanks, None);
    for day in 1..=total_days {
        cells.push(Some(day));
    }
    while cells.len() % 7 != 0 {
        cells.push(None);
    }
    cells
}

/// Parse an `HH:MM` string into `(hour, minute)`. Falls back to default publish time (`19:00`).
pub fn parse_hh_mm(raw: &str) -> (u32, u32) {
    let normalized = normalize_hh_mm(raw).unwrap_or_else(default_publish_time);
    if let Some((h, m)) = normalized.split_once(':') {
        if let (Ok(hour), Ok(minute)) = (h.parse::<u32>(), m.parse::<u32>()) {
            return (hour.min(23), minute.min(59));
        }
    }
    (19, 0)
}

/// Format `(hour, minute)` as `HH:MM` with clamping to `00:00..=23:59`.
pub fn format_hh_mm(hour: u32, minute: u32) -> String {
    format!("{:02}:{:02}", hour.min(23), minute.min(59))
}

/// Material UI Dark Mode interactive calendar date picker (`YYYY-MM-DD`).
///
/// Renders a dark field button with `CALENDAR_BLANK` icon and opens a Vietnamese
/// Monday-first calendar popup when clicked. Returns `true` when `date_str` changes.
pub fn date_picker(
    ui: &mut egui::Ui,
    id_salt: impl std::hash::Hash,
    date_str: &mut String,
    enabled: bool,
) -> bool {
    let base_id = ui.make_persistent_id(id_salt);
    let popup_id = base_id.with("date_popup");
    let view_state_id = base_id.with("view_ym");

    let today = Local::now().date_naive();
    let parsed = parse_date(date_str);
    let active_date = parsed.unwrap_or(today);
    let display_text = format_date(active_date);

    let is_open = ui.memory(|m| m.is_popup_open(popup_id));
    if !enabled && is_open {
        ui.memory_mut(|m| m.close_popup());
    }

    let (fill, stroke, text_color) = if !enabled {
        (
            theme::BG_CARD_ELEVATED,
            Stroke::new(1.0_f32, theme::BORDER),
            theme::TEXT_MUTED,
        )
    } else if is_open {
        (
            theme::BG_HOVER,
            Stroke::new(1.0_f32, theme::BORDER_ACTIVE),
            theme::TEXT_PRIMARY,
        )
    } else {
        (
            theme::BG_INPUT,
            Stroke::new(1.0_f32, theme::BORDER_INPUT),
            theme::TEXT_PRIMARY,
        )
    };

    let prev_button_padding = ui.spacing().button_padding;
    let prev_interact_y = ui.spacing().interact_size.y;
    ui.spacing_mut().button_padding = egui::vec2(8.0, 3.0);
    ui.spacing_mut().interact_size.y = CONTROL_HEIGHT;

    let trigger_btn = egui::Button::new(
        RichText::new(format!(
            "{} {}",
            egui_phosphor::regular::CALENDAR_BLANK,
            display_text
        ))
        .monospace()
        .size(12.0)
        .color(text_color),
    )
    .fill(fill)
    .stroke(stroke)
    .corner_radius(CornerRadius::same(6))
    .min_size(egui::vec2(112.0, CONTROL_HEIGHT));

    let resp = ui.add_enabled(enabled, trigger_btn).with_action_cursor();

    ui.spacing_mut().button_padding = prev_button_padding;
    ui.spacing_mut().interact_size.y = prev_interact_y;
    if resp.clicked() {
        if !is_open {
            ui.ctx().data_mut(|d| {
                d.insert_temp(view_state_id, (active_date.year(), active_date.month()));
            });
        }
        ui.memory_mut(|m| m.toggle_popup(popup_id));
    }

    let mut changed = false;

    egui::popup_below_widget(
        ui,
        popup_id,
        &resp,
        egui::PopupCloseBehavior::CloseOnClickOutside,
        |ui| {
            ui.set_min_width(256.0);
            ui.set_max_width(272.0);

            let (mut view_year, mut view_month) = ui
                .ctx()
                .data(|d| d.get_temp::<(i32, u32)>(view_state_id))
                .unwrap_or((active_date.year(), active_date.month()));

            // Header: Month nav + Year nav + Today shortcut
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;

                if ui
                    .add(nav_icon_button(egui_phosphor::regular::CARET_LEFT))
                    .with_action_cursor()
                    .on_hover_text("Tháng trước")
                    .clicked()
                {
                    let (y, m) = step_month(view_year, view_month, -1);
                    view_year = y;
                    view_month = m;
                }

                ui.label(
                    RichText::new(format!("Thg {:02}", view_month))
                        .strong()
                        .size(12.5)
                        .color(theme::TEXT_PRIMARY),
                );

                if ui
                    .add(nav_icon_button(egui_phosphor::regular::CARET_RIGHT))
                    .with_action_cursor()
                    .on_hover_text("Tháng sau")
                    .clicked()
                {
                    let (y, m) = step_month(view_year, view_month, 1);
                    view_year = y;
                    view_month = m;
                }

                ui.add_space(4.0);

                if ui
                    .add(nav_icon_button(egui_phosphor::regular::CARET_LEFT))
                    .with_action_cursor()
                    .on_hover_text("Năm trước")
                    .clicked()
                {
                    view_year = (view_year - 1).clamp(1970, 2100);
                }

                ui.label(
                    RichText::new(format!("{view_year}"))
                        .monospace()
                        .strong()
                        .size(12.5)
                        .color(theme::TEXT_PRIMARY),
                );

                if ui
                    .add(nav_icon_button(egui_phosphor::regular::CARET_RIGHT))
                    .with_action_cursor()
                    .on_hover_text("Năm sau")
                    .clicked()
                {
                    view_year = (view_year + 1).clamp(1970, 2100);
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let today_btn = egui::Button::new(
                        RichText::new("Hôm nay")
                            .size(11.0)
                            .strong()
                            .color(theme::ACCENT_EMERALD),
                    )
                    .fill(theme::ACCENT_EMERALD.gamma_multiply(0.14))
                    .stroke(Stroke::new(1.0_f32, theme::ACCENT_EMERALD.gamma_multiply(0.5)))
                    .corner_radius(CornerRadius::same(5))
                    .min_size(egui::vec2(54.0, 22.0));

                    if ui.add(today_btn).with_action_cursor().clicked() {
                        let new_str = format_date(today);
                        if *date_str != new_str {
                            *date_str = new_str;
                            changed = true;
                        }
                        view_year = today.year();
                        view_month = today.month();
                        ui.memory_mut(|m| m.close_popup());
                    }
                });
            });

            ui.add_space(4.0);
            ui.separator();
            ui.add_space(4.0);

            // 7-column Vietnamese weekday calendar grid
            let cells = month_calendar_cells(view_year, view_month);
            egui::Grid::new(base_id.with("cal_grid"))
                .num_columns(7)
                .spacing([4.0, 4.0])
                .min_col_width(30.0)
                .show(ui, |ui| {
                    for (col_idx, header) in WEEKDAY_HEADERS_VI.iter().enumerate() {
                        let color = if col_idx == 6 {
                            theme::ACCENT_AMBER
                        } else {
                            theme::TEXT_MUTED
                        };
                        ui.vertical_centered(|ui| {
                            ui.label(RichText::new(*header).size(11.0).strong().color(color));
                        });
                    }
                    ui.end_row();

                    for week in cells.chunks(7) {
                        for cell in week {
                            match cell {
                                None => {
                                    ui.allocate_exact_size(
                                        egui::vec2(30.0, 24.0),
                                        egui::Sense::hover(),
                                    );
                                }
                                Some(day) => {
                                    let cell_date = NaiveDate::from_ymd_opt(view_year, view_month, *day);
                                    let is_selected = cell_date.is_some() && cell_date == parsed;
                                    let is_today = cell_date == Some(today);

                                    let (cell_fill, cell_stroke, cell_text_color, is_strong) =
                                        if is_selected {
                                            (
                                                theme::ACCENT_PRIMARY,
                                                if is_today {
                                                    Stroke::new(1.5_f32, theme::ACCENT_EMERALD)
                                                } else {
                                                    Stroke::new(1.0_f32, theme::ACCENT_PRIMARY)
                                                },
                                                theme::TEXT_ON_ACCENT,
                                                true,
                                            )
                                        } else if is_today {
                                            (
                                                theme::BG_CARD_ELEVATED,
                                                Stroke::new(1.5_f32, theme::ACCENT_EMERALD),
                                                theme::ACCENT_EMERALD,
                                                true,
                                            )
                                        } else {
                                            (
                                                Color32::TRANSPARENT,
                                                Stroke::NONE,
                                                theme::TEXT_PRIMARY,
                                                false,
                                            )
                                        };

                                    let mut label = RichText::new(format!("{day:2}"))
                                        .monospace()
                                        .size(12.0)
                                        .color(cell_text_color);
                                    if is_strong {
                                        label = label.strong();
                                    }

                                    let day_btn = egui::Button::new(label)
                                        .fill(cell_fill)
                                        .stroke(cell_stroke)
                                        .corner_radius(CornerRadius::same(5))
                                        .min_size(egui::vec2(30.0, 24.0));

                                    if ui.add(day_btn).with_action_cursor().clicked() {
                                        if let Some(d) = cell_date {
                                            let new_str = format_date(d);
                                            if *date_str != new_str {
                                                *date_str = new_str;
                                                changed = true;
                                            }
                                        }
                                        ui.memory_mut(|m| m.close_popup());
                                    }
                                }
                            }
                        }
                        ui.end_row();
                    }
                });

            // Quick +1 day helper row
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!(
                        "{} Đang chọn: {}",
                        egui_phosphor::regular::CALENDAR_CHECK,
                        display_text
                    ))
                    .size(11.0)
                    .color(theme::TEXT_SECONDARY),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let tomorrow = today + Duration::days(1);
                    let tmr_btn = egui::Button::new(
                        RichText::new("Ngày mai").size(10.5).color(theme::TEXT_SECONDARY),
                    )
                    .fill(theme::BG_CARD_ELEVATED)
                    .stroke(Stroke::new(1.0_f32, theme::BORDER))
                    .corner_radius(CornerRadius::same(4))
                    .min_size(egui::vec2(54.0, 20.0));
                    if ui.add(tmr_btn).with_action_cursor().clicked() {
                        let new_str = format_date(tomorrow);
                        if *date_str != new_str {
                            *date_str = new_str;
                            changed = true;
                        }
                        view_year = tomorrow.year();
                        view_month = tomorrow.month();
                        ui.memory_mut(|m| m.close_popup());
                    }
                });
            });

            ui.ctx().data_mut(|d| {
                d.insert_temp(view_state_id, (view_year, view_month));
            });
        },
    );

    changed
}

fn nav_icon_button(icon: &str) -> egui::Button<'static> {
    egui::Button::new(RichText::new(icon.to_string()).size(12.0).color(theme::TEXT_PRIMARY))
        .fill(theme::BG_CARD_ELEVATED)
        .stroke(Stroke::new(1.0_f32, theme::BORDER_INPUT))
        .corner_radius(CornerRadius::same(5))
        .min_size(egui::vec2(22.0, 22.0))
}

/// Material UI Dark Mode interactive time picker (`HH:MM`) using Hour (`00`..`23`) and
/// Minute (`00`..`59`) ComboBoxes with a `CLOCK` Phosphor icon.
///
/// Renders directly into the caller's horizontal layout (when already horizontal) so there is
/// no nested `ui.horizontal(...)` vertical drift when placed beside `date_picker`.
/// Returns `true` whenever hour or minute changes, always formatting `time_str` as `HH:MM`.
pub fn time_picker(
    ui: &mut egui::Ui,
    id_salt: impl std::hash::Hash,
    time_str: &mut String,
    enabled: bool,
) -> bool {
    let base_id = ui.make_persistent_id(id_salt);
    let (cur_hour, cur_min) = parse_hh_mm(time_str);
    let mut new_hour = cur_hour;
    let mut new_min = cur_min;

    if ui.layout().is_horizontal() {
        render_time_picker_widgets(ui, base_id, cur_hour, cur_min, &mut new_hour, &mut new_min, enabled);
    } else {
        let row_w = ui.available_width().max(130.0);
        ui.allocate_ui_with_layout(
            egui::vec2(row_w, CONTROL_HEIGHT),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                render_time_picker_widgets(
                    ui,
                    base_id,
                    cur_hour,
                    cur_min,
                    &mut new_hour,
                    &mut new_min,
                    enabled,
                );
            },
        );
    }

    if new_hour != cur_hour || new_min != cur_min {
        *time_str = format_hh_mm(new_hour, new_min);
        true
    } else {
        false
    }
}

fn render_time_picker_widgets(
    ui: &mut egui::Ui,
    base_id: egui::Id,
    cur_hour: u32,
    cur_min: u32,
    new_hour: &mut u32,
    new_min: &mut u32,
    enabled: bool,
) {
    let prev_item_spacing = ui.spacing().item_spacing;
    let prev_button_padding = ui.spacing().button_padding;
    let prev_interact_y = ui.spacing().interact_size.y;

    ui.spacing_mut().item_spacing.x = 3.0;
    ui.spacing_mut().button_padding = egui::vec2(6.0, 3.0);
    ui.spacing_mut().interact_size.y = CONTROL_HEIGHT;

    let icon_color = if enabled {
        theme::TEXT_SECONDARY
    } else {
        theme::TEXT_MUTED
    };
    let value_color = if enabled {
        theme::TEXT_PRIMARY
    } else {
        theme::TEXT_MUTED
    };

    ui.label(
        RichText::new(egui_phosphor::regular::CLOCK)
            .size(13.0)
            .color(icon_color),
    );

    if enabled {
        egui::ComboBox::from_id_salt(base_id.with("hour"))
            .width(46.0)
            .selected_text(
                RichText::new(format!("{cur_hour:02}"))
                    .monospace()
                    .size(12.0)
                    .color(value_color),
            )
            .show_ui(ui, |ui| {
                for h in 0u32..24 {
                    ui.selectable_value(
                        new_hour,
                        h,
                        RichText::new(format!("{h:02}")).monospace().size(12.0),
                    )
                    .with_action_cursor();
                }
            })
            .response
            .with_action_cursor();
    } else {
        render_disabled_time_segment(ui, format!("{cur_hour:02}"));
    }

    ui.label(
        RichText::new(":")
            .monospace()
            .strong()
            .size(12.0)
            .color(icon_color),
    );

    if enabled {
        egui::ComboBox::from_id_salt(base_id.with("minute"))
            .width(46.0)
            .selected_text(
                RichText::new(format!("{cur_min:02}"))
                    .monospace()
                    .size(12.0)
                    .color(value_color),
            )
            .show_ui(ui, |ui| {
                for m in 0u32..60 {
                    ui.selectable_value(
                        new_min,
                        m,
                        RichText::new(format!("{m:02}")).monospace().size(12.0),
                    )
                    .with_action_cursor();
                }
            })
            .response
            .with_action_cursor();
    } else {
        render_disabled_time_segment(ui, format!("{cur_min:02}"));
    }

    ui.spacing_mut().item_spacing = prev_item_spacing;
    ui.spacing_mut().button_padding = prev_button_padding;
    ui.spacing_mut().interact_size.y = prev_interact_y;
}

fn render_disabled_time_segment(ui: &mut egui::Ui, value: String) {
    let btn = egui::Button::new(
        RichText::new(format!("{value} {}", egui_phosphor::regular::CARET_DOWN))
            .monospace()
            .size(12.0)
            .color(theme::TEXT_MUTED),
    )
    .fill(theme::BG_CARD_ELEVATED)
    .stroke(Stroke::new(1.0_f32, theme::BORDER))
    .corner_radius(CornerRadius::same(6))
    .min_size(egui::vec2(46.0, CONTROL_HEIGHT));
    ui.add_enabled(false, btn).with_action_cursor();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_in_month_handles_leap_and_non_leap_years() {
        assert_eq!(days_in_month(2024, 2), 29);
        assert_eq!(days_in_month(2025, 2), 28);
        assert_eq!(days_in_month(2000, 2), 29);
        assert_eq!(days_in_month(1900, 2), 28);
        assert_eq!(days_in_month(2026, 1), 31);
        assert_eq!(days_in_month(2026, 4), 30);
        assert_eq!(days_in_month(2026, 12), 31);
    }

    #[test]
    fn step_month_crosses_year_boundaries_cleanly() {
        assert_eq!(step_month(2026, 1, -1), (2025, 12));
        assert_eq!(step_month(2026, 12, 1), (2027, 1));
        assert_eq!(step_month(2026, 6, 1), (2026, 7));
        assert_eq!(step_month(2026, 6, -1), (2026, 5));
    }

    #[test]
    fn month_calendar_cells_monday_first_alignment() {
        // 2026-12-01 is Tuesday (weekday index 1 from Monday -> 1 leading blank).
        let cells = month_calendar_cells(2026, 12);
        assert_eq!(cells.len() % 7, 0);
        assert_eq!(cells[0], None);
        assert_eq!(cells[1], Some(1));
        assert_eq!(cells.iter().flatten().count(), 31);
        assert_eq!(cells.iter().flatten().copied().max(), Some(31));

        // 2026-06-01 is Monday (weekday index 0 -> 0 leading blanks).
        let june = month_calendar_cells(2026, 6);
        assert_eq!(june[0], Some(1));
        assert_eq!(june.iter().flatten().count(), 30);
        assert_eq!(june.len() % 7, 0);
    }

    #[test]
    fn parse_and_format_date_and_time_helpers() {
        let d = parse_date("2026-05-09").expect("valid date");
        assert_eq!(format_date(d), "2026-05-09");
        assert!(parse_date("invalid").is_none());
        assert!(parse_date("2026-02-30").is_none());

        assert_eq!(parse_hh_mm("08:05"), (8, 5));
        assert_eq!(parse_hh_mm("9:5"), (9, 5));
        assert_eq!(parse_hh_mm("23:59"), (23, 59));
        assert_eq!(parse_hh_mm("bad"), (19, 0));

        assert_eq!(format_hh_mm(7, 3), "07:03");
        assert_eq!(format_hh_mm(25, 99), "23:59");
    }

    #[test]
    fn date_and_time_pickers_share_exact_vertical_center_and_height() {
        let ctx = egui::Context::default();
        theme::apply_theme(&ctx);

        for enabled in [true, false] {
            let mut date_str = "2026-12-10".to_string();
            let mut time_str = "19:00".to_string();
            let mut date_rect = egui::Rect::NOTHING;
            let mut time_rect = egui::Rect::NOTHING;

            let _ = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    ui.allocate_ui_with_layout(
                        egui::vec2(320.0, CONTROL_HEIGHT),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            ui.spacing_mut().interact_size.y = CONTROL_HEIGHT;
                            ui.spacing_mut().item_spacing.x = 6.0;

                            let before_date = ui.min_rect();
                            date_picker(ui, ("test_date", enabled), &mut date_str, enabled);
                            date_rect = ui.min_rect();
                            let _ = before_date;

                            let x_after_date = ui.cursor().min.x;
                            time_picker(ui, ("test_time", enabled), &mut time_str, enabled);
                            let full_rect = ui.min_rect();
                            time_rect = egui::Rect::from_min_max(
                                egui::pos2(x_after_date, full_rect.min.y),
                                full_rect.max,
                            );
                        },
                    );
                });
            });

            assert!(
                (date_rect.height() - CONTROL_HEIGHT).abs() <= 1.0,
                "enabled={enabled}: date_picker height {} != CONTROL_HEIGHT {}",
                date_rect.height(),
                CONTROL_HEIGHT
            );
            assert!(
                (time_rect.height() - CONTROL_HEIGHT).abs() <= 1.0,
                "enabled={enabled}: combined row height {} drifted from CONTROL_HEIGHT {}",
                time_rect.height(),
                CONTROL_HEIGHT
            );
            assert!(
                (date_rect.center().y - time_rect.center().y).abs() <= 0.5,
                "enabled={enabled}: vertical center mismatch date={} vs time={}",
                date_rect.center().y,
                time_rect.center().y
            );
        }
    }
}
