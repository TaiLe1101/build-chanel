use std::f32::consts::{FRAC_PI_2, TAU};

use eframe::egui::{self, Align2, Color32, CornerRadius, FontId, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Vec2};

use crate::models::{DashboardStats, EpisodeStatus, PipelineProgress, SeriesPlan};
use crate::ui::theme::{self, ResponseCursorExt};

#[derive(Debug, Default)]
pub struct DashboardState {
    /// `None` means "Tất cả kế hoạch" (aggregate across all plans).
    pub selected_plan_id: Option<String>,
}

#[derive(Debug, Clone)]
pub enum DashboardAction {
    JumpToPlanner(Option<String>),
}

pub fn render_dashboard(
    ui: &mut egui::Ui,
    state: &mut DashboardState,
    plans: &[SeriesPlan],
    progress: &PipelineProgress,
) -> Option<DashboardAction> {
    let mut action = None;

    // Validate selected_plan_id still exists
    if let Some(id) = &state.selected_plan_id {
        if !plans.iter().any(|p| &p.id == id) {
            state.selected_plan_id = None;
        }
    }

    let selected_plan = state
        .selected_plan_id
        .as_deref()
        .and_then(|id| plans.iter().find(|p| p.id == id));

    let stats = match selected_plan {
        Some(plan) => plan.stats(),
        None => DashboardStats::from_plans(plans),
    };

    egui::ScrollArea::vertical()
        .id_salt("dashboard_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            // Header (Row 1: Title + wrapped subtitle, Row 2: Plan Selector)
            ui.label(
                RichText::new(format!(
                    "{} Tổng quan kênh (Dashboard)",
                    egui_phosphor::regular::CHART_PIE_SLICE
                ))
                .size(22.0)
                .strong()
                .color(theme::TEXT_PRIMARY),
            );
            ui.add(
                egui::Label::new(
                    RichText::new(
                        "Theo dõi tiến độ thực thi kế hoạch, số video đã xuất bản và lịch đăng sắp tới.",
                    )
                    .size(12.5)
                    .color(theme::TEXT_SECONDARY),
                )
                .wrap(),
            );

            ui.add_space(6.0);

            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new("Kế hoạch:")
                        .size(12.5)
                        .color(theme::TEXT_SECONDARY),
                );
                let selected_label = selected_plan
                    .map(|p| p.name.as_str())
                    .unwrap_or("Tất cả kế hoạch");
                let combo_w = (ui.available_width() - 90.0).clamp(160.0, 320.0);

                egui::ComboBox::from_id_salt("dashboard_plan_selector")
                    .width(combo_w)
                    .selected_text(selected_label)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            &mut state.selected_plan_id,
                            None,
                            "Tất cả kế hoạch",
                        )
                        .with_action_cursor();
                        for plan in plans {
                            let label = format!(
                                "{} ({}/{})",
                                plan.name,
                                plan.published_count(),
                                plan.episodes.len()
                            );
                            ui.selectable_value(
                                &mut state.selected_plan_id,
                                Some(plan.id.clone()),
                                label,
                            )
                            .with_action_cursor();
                        }
                    })
                    .response
                    .with_action_cursor();
            });

            ui.add_space(14.0);

            // 4 KPI Summary Cards
            ui.columns(4, |cols| {
                kpi_card(
                    &mut cols[0],
                    egui_phosphor::fill::CHECK_CIRCLE,
                    "Video đã đăng",
                    &format!("{} / {}", stats.published_count, stats.total_episodes),
                    &format!("Trong {} kế hoạch", stats.total_plans),
                    theme::ACCENT_EMERALD,
                );
                kpi_card(
                    &mut cols[1],
                    egui_phosphor::fill::CHART_DONUT,
                    "Tiến độ kế hoạch",
                    &format!("{:.1}%", stats.completion_pct),
                    if stats.total_episodes == 0 {
                        "Chưa có tập nào"
                    } else if stats.completion_pct >= 100.0 {
                        "Đã hoàn thành series"
                    } else {
                        "Tỷ lệ tập đã xuất bản"
                    },
                    theme::ACCENT_INDIGO,
                );
                let pending_subtitle = if stats.video_ready_count > 0 {
                    format!("{} video đã tạo sẵn chờ đăng", stats.video_ready_count)
                } else if progress.state.is_busy() {
                    "Pipeline đang hoạt động".to_string()
                } else {
                    "Sẵn sàng tự động hóa".to_string()
                };
                kpi_card(
                    &mut cols[2],
                    egui_phosphor::fill::CLOCK_COUNTDOWN,
                    "Đang xử lý / Chờ đăng",
                    &format!(
                        "{} / {}",
                        stats.in_progress_count,
                        stats.planned_count + stats.video_ready_count
                    ),
                    &pending_subtitle,
                    theme::ACCENT_AMBER,
                );
                kpi_card(
                    &mut cols[3],
                    egui_phosphor::fill::WARNING_CIRCLE,
                    "Lỗi cần xử lý",
                    &format!("{}", stats.failed_count),
                    if stats.failed_count == 0 {
                        "Không có lỗi phát sinh"
                    } else {
                        "Kiểm tra ở mục Kế hoạch"
                    },
                    theme::ACCENT_ROSE,
                );
            });

            ui.add_space(14.0);

            // Charts Section (2 side-by-side custom-painted egui::Painter charts)
            ui.columns(2, |cols| {
                theme::card_frame().show(&mut cols[0], |ui| {
                    ui.set_min_height(300.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!(
                                "{} Biểu đồ % Thực thi kế hoạch",
                                egui_phosphor::regular::CHART_DONUT
                            ))
                            .size(15.0)
                            .strong()
                            .color(theme::TEXT_PRIMARY),
                        );
                    });
                    ui.add(
                        egui::Label::new(
                            RichText::new("Phân bố trạng thái các tập trong kế hoạch")
                                .size(12.0)
                                .color(theme::TEXT_SECONDARY),
                        )
                        .wrap(),
                    );
                    ui.add_space(10.0);
                    render_donut_chart(ui, &stats);
                });

                theme::card_frame().show(&mut cols[1], |ui| {
                    ui.set_min_height(300.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!(
                                "{} Biểu đồ Video đã đăng theo ngày",
                                egui_phosphor::regular::CHART_BAR
                            ))
                            .size(15.0)
                            .strong()
                            .color(theme::TEXT_PRIMARY),
                        );
                    });
                    if stats.daily_uploads.is_empty() {
                        ui.add(
                            egui::Label::new(
                                RichText::new(
                                    "Chưa có video đăng theo ngày — hiển thị phân bố trạng thái tập hiện tại",
                                )
                                .size(12.0)
                                .color(theme::TEXT_SECONDARY),
                            )
                            .wrap(),
                        );
                    } else {
                        ui.add(
                            egui::Label::new(
                                RichText::new("Số lượng video đã xuất bản theo từng ngày")
                                    .size(12.0)
                                    .color(theme::TEXT_SECONDARY),
                            )
                            .wrap(),
                        );
                    }
                    ui.add_space(10.0);
                    render_bar_chart(ui, &stats);
                });
            });

            ui.add_space(14.0);

            // Active Series Progress & Next Scheduled Episodes
            let focus_plan = selected_plan
                .or_else(|| plans.iter().find(|p| p.is_active))
                .or_else(|| plans.first());

            theme::card_frame().show(ui, |ui| {
                theme::horizontal_split_row(
                    ui,
                    |ui| {
                        if ui
                            .add(theme::primary_button(format!(
                                "{} Mở Kế hoạch & Tự động",
                                egui_phosphor::regular::ARROW_RIGHT
                            )))
                            .with_action_cursor()
                            .clicked()
                        {
                            action = Some(DashboardAction::JumpToPlanner(
                                focus_plan.map(|p| p.id.clone()),
                            ));
                        }
                    },
                    |ui| {
                        ui.add(
                            egui::Label::new(
                                RichText::new(format!(
                                    "{} Tiến độ Series & Tập sắp thực hiện",
                                    egui_phosphor::regular::ROCKET_LAUNCH
                                ))
                                .size(15.5)
                                .strong()
                                .color(theme::TEXT_PRIMARY),
                            )
                            .truncate(),
                        );
                    },
                );

                ui.add_space(10.0);

                match focus_plan {
                    Some(plan) => {
                        let pct = plan.completion_pct();
                        ui.horizontal_wrapped(|ui| {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&plan.name)
                                        .size(14.5)
                                        .strong()
                                        .color(theme::TEXT_PRIMARY),
                                )
                                .wrap(),
                            );
                            theme::status_pill(
                                ui,
                                &format!(
                                    "{}/{} tập ({:.1}%)",
                                    plan.published_count(),
                                    plan.episodes.len(),
                                    pct
                                ),
                                theme::ACCENT_INDIGO,
                            );
                        });
                        ui.add_space(6.0);
                        ui.add(
                            egui::ProgressBar::new((pct / 100.0).clamp(0.0, 1.0))
                                .desired_height(10.0)
                                .fill(theme::ACCENT_EMERALD)
                                .text(format!("{pct:.1}% hoàn thành")),
                        );

                        ui.add_space(12.0);
                        ui.label(
                            RichText::new("Các tập tiếp theo cần thực hiện:")
                                .size(12.5)
                                .strong()
                                .color(theme::TEXT_SECONDARY),
                        );
                        ui.add_space(6.0);

                        let upcoming: Vec<_> = plan
                            .episodes
                            .iter()
                            .filter(|e| e.status != EpisodeStatus::Published)
                            .take(4)
                            .collect();

                        if upcoming.is_empty() {
                            ui.label(
                                RichText::new(format!(
                                    "{} Tuyệt vời! Tất cả các tập trong series này đã được xuất bản.",
                                    egui_phosphor::regular::CONFETTI
                                ))
                                .color(theme::ACCENT_EMERALD),
                            );
                        } else {
                            for ep in upcoming {
                                egui::Frame::new()
                                    .fill(theme::BG_CARD_ELEVATED)
                                    .stroke(Stroke::new(1.0_f32, theme::BORDER))
                                    .corner_radius(CornerRadius::same(7))
                                    .inner_margin(egui::Margin::symmetric(10, 7))
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        theme::horizontal_split_row(
                                            ui,
                                            |ui| {
                                                theme::status_pill(
                                                    ui,
                                                    theme::episode_status_vi(ep.status),
                                                    theme::episode_status_color(ep.status),
                                                );
                                            },
                                            |ui| {
                                                ui.label(
                                                    RichText::new(format!("#{:02}", ep.index))
                                                        .monospace()
                                                        .strong()
                                                        .color(theme::ACCENT_INDIGO),
                                                );
                                                ui.add(
                                                    egui::Label::new(
                                                        RichText::new(format!(
                                                            "{} {}  {} {}  •  {:.0} phút",
                                                            egui_phosphor::regular::CALENDAR_BLANK,
                                                            ep.scheduled_date,
                                                            egui_phosphor::regular::CLOCK,
                                                            ep.effective_scheduled_time(),
                                                            ep.target_duration_mins
                                                        ))
                                                        .size(12.0)
                                                        .color(theme::TEXT_SECONDARY),
                                                    )
                                                    .truncate(),
                                                );
                                            },
                                        );
                                        ui.add_space(3.0);
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(&ep.title)
                                                    .strong()
                                                    .color(theme::TEXT_PRIMARY),
                                            )
                                            .wrap(),
                                        );
                                    });
                                ui.add_space(4.0);
                            }
                        }
                    }
                    None => {
                        ui.add_space(12.0);
                        ui.vertical_centered(|ui| {
                            ui.label(
                                RichText::new(egui_phosphor::regular::SPARKLE)
                                    .size(32.0)
                                    .color(theme::ACCENT_INDIGO),
                            );
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new("Chưa có kế hoạch nội dung nào.")
                                    .size(14.5)
                                    .strong()
                                    .color(theme::TEXT_PRIMARY),
                            );
                            ui.add(
                                egui::Label::new(
                                    RichText::new(
                                        "Chuyển sang mục Kế hoạch & Tự động để tạo kế hoạch 30+ tập bằng Gemini AI.",
                                    )
                                    .size(12.5)
                                    .color(theme::TEXT_SECONDARY),
                                )
                                .wrap(),
                            );
                        });
                        ui.add_space(12.0);
                    }
                }
            });
        });

    action
}

fn kpi_card(
    ui: &mut egui::Ui,
    icon: &str,
    title: &str,
    value: &str,
    subtitle: &str,
    accent: Color32,
) {
    theme::accent_card_frame(accent).show(ui, |ui| {
        ui.set_min_height(92.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new(icon).size(18.0).color(accent));
            ui.add(
                egui::Label::new(
                    RichText::new(title)
                        .size(12.5)
                        .color(theme::TEXT_SECONDARY),
                )
                .truncate(),
            );
        });
        ui.add_space(6.0);
        ui.label(
            RichText::new(value)
                .size(24.0)
                .strong()
                .color(theme::TEXT_PRIMARY),
        );
        ui.add_space(2.0);
        ui.add(
            egui::Label::new(
                RichText::new(subtitle)
                    .size(11.5)
                    .color(theme::TEXT_MUTED),
            )
            .wrap(),
        );
    });
}

fn render_donut_chart(ui: &mut egui::Ui, stats: &DashboardStats) {
    let segments = [
        ("Đã đăng", stats.published_count, theme::ACCENT_EMERALD),
        ("Đã tạo video", stats.video_ready_count, theme::ACCENT_SKY),
        ("Đang xử lý", stats.in_progress_count, theme::ACCENT_AMBER),
        ("Lỗi", stats.failed_count, theme::ACCENT_ROSE),
        ("Chờ chạy", stats.planned_count, theme::ACCENT_SLATE),
    ];

    let total = stats.total_episodes;
    let avail_w = ui.available_width();
    let stack_vertically = avail_w < 340.0;
    let diameter = if stack_vertically {
        (avail_w * 0.65).clamp(130.0, 180.0)
    } else {
        (avail_w * 0.44).clamp(140.0, 200.0)
    };

    let draw_donut = |ui: &mut egui::Ui| {
        let chart_size = Vec2::splat(diameter);
        let (rect, response) = ui.allocate_exact_size(chart_size, Sense::hover());
        let painter = ui.painter_at(rect);

        let center = rect.center();
        let radius = diameter * 0.37;
        let thickness = diameter * 0.11;

        // Background track ring
        draw_arc(
            &painter,
            center,
            radius,
            0.0,
            TAU,
            Stroke::new(thickness, theme::BG_CARD_ELEVATED),
        );

        if total > 0 {
            let mut start_angle = -FRAC_PI_2;
            for &(_, count, color) in &segments {
                if count == 0 {
                    continue;
                }
                let frac = count as f32 / total as f32;
                let sweep = frac * TAU;
                // Small visual gap when multiple segments exist
                let gap = if count < total { 0.03 } else { 0.0 };
                let seg_sweep = (sweep - gap).max(0.02);
                draw_arc(
                    &painter,
                    center,
                    radius,
                    start_angle,
                    start_angle + seg_sweep,
                    Stroke::new(thickness, color),
                );
                start_angle += sweep;
            }
        }

        // Center text
        let pct_font_size = (diameter * 0.12).clamp(16.0, 24.0);
        painter.text(
            Pos2::new(center.x, center.y - 8.0),
            Align2::CENTER_CENTER,
            format!("{:.1}%", stats.completion_pct),
            FontId::proportional(pct_font_size),
            theme::TEXT_PRIMARY,
        );
        painter.text(
            Pos2::new(center.x, center.y + 13.0),
            Align2::CENTER_CENTER,
            "Hoàn thành",
            FontId::proportional(11.5),
            theme::TEXT_SECONDARY,
        );

        // Hover tooltip
        if response.hovered() {
            response.on_hover_ui(|ui| {
                ui.label(RichText::new("Chi tiết tiến độ").strong());
                ui.separator();
                for (label, count, color) in segments {
                    let pct = if total > 0 {
                        (count as f32 / total as f32) * 100.0
                    } else {
                        0.0
                    };
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("●").color(color));
                        ui.label(format!("{label}: {count} ({pct:.1}%)"));
                    });
                }
            });
        }
    };

    let draw_legend = |ui: &mut egui::Ui| {
        for (label, count, color) in segments {
            let pct = if total > 0 {
                (count as f32 / total as f32) * 100.0
            } else {
                0.0
            };
            theme::horizontal_split_row(
                ui,
                |ui| {
                    ui.label(
                        RichText::new(format!("{count} ({pct:.0}%)"))
                            .size(12.0)
                            .strong()
                            .color(theme::TEXT_SECONDARY),
                    );
                },
                |ui| {
                    ui.label(
                        RichText::new(egui_phosphor::fill::CIRCLE)
                            .size(10.0)
                            .color(color),
                    );
                    ui.add(
                        egui::Label::new(
                            RichText::new(label)
                                .size(12.5)
                                .color(theme::TEXT_PRIMARY),
                        )
                        .truncate(),
                    );
                },
            );
            ui.add_space(6.0);
        }
    };

    if stack_vertically {
        ui.vertical(|ui| {
            ui.vertical_centered(draw_donut);
            ui.add_space(8.0);
            draw_legend(ui);
        });
    } else {
        ui.horizontal(|ui| {
            draw_donut(ui);
            ui.add_space(12.0);
            ui.vertical(|ui| {
                ui.add_space(12.0);
                draw_legend(ui);
            });
        });
    }
}

fn draw_arc(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    start_angle: f32,
    end_angle: f32,
    stroke: Stroke,
) {
    let sweep = end_angle - start_angle;
    if sweep <= 0.0001 {
        return;
    }
    let steps = ((sweep / TAU) * 96.0).ceil().clamp(6.0, 96.0) as usize;
    let mut points = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let angle = start_angle + sweep * t;
        points.push(Pos2::new(
            center.x + radius * angle.cos(),
            center.y + radius * angle.sin(),
        ));
    }
    painter.add(egui::Shape::line(points, stroke));
}

fn render_bar_chart(ui: &mut egui::Ui, stats: &DashboardStats) {
    // Prepare bars: either daily uploads (up to last 12 days) or status distribution fallback
    let bars: Vec<(String, String, usize, Color32)> = if !stats.daily_uploads.is_empty() {
        let slice = if stats.daily_uploads.len() > 12 {
            &stats.daily_uploads[stats.daily_uploads.len() - 12..]
        } else {
            &stats.daily_uploads[..]
        };
        slice
            .iter()
            .map(|(date, count)| {
                let short = if date.len() >= 10 {
                    date[5..10].to_string()
                } else {
                    date.clone()
                };
                (short, date.clone(), *count, theme::ACCENT_INDIGO)
            })
            .collect()
    } else {
        vec![
            (
                "Đã đăng".to_string(),
                "Video đã xuất bản".to_string(),
                stats.published_count,
                theme::ACCENT_EMERALD,
            ),
            (
                "Đã tạo".to_string(),
                "Đã tạo video xem trước".to_string(),
                stats.video_ready_count,
                theme::ACCENT_SKY,
            ),
            (
                "Đang chạy".to_string(),
                "Đang xử lý pipeline".to_string(),
                stats.in_progress_count,
                theme::ACCENT_AMBER,
            ),
            (
                "Chờ chạy".to_string(),
                "Tập đã lên lịch".to_string(),
                stats.planned_count,
                theme::ACCENT_INDIGO,
            ),
            (
                "Lỗi".to_string(),
                "Tập gặp lỗi".to_string(),
                stats.failed_count,
                theme::ACCENT_ROSE,
            ),
        ]
    };

    let avail_w = ui.available_width().max(240.0);
    let chart_size = Vec2::new(avail_w, 210.0);
    let (rect, response) = ui.allocate_exact_size(chart_size, Sense::hover());
    let painter = ui.painter_at(rect);

    let pad_left = 34.0;
    let pad_right = 12.0;
    let pad_top = 18.0;
    let pad_bottom = 28.0;

    let plot = Rect::from_min_max(
        Pos2::new(rect.left() + pad_left, rect.top() + pad_top),
        Pos2::new(rect.right() - pad_right, rect.bottom() - pad_bottom),
    );

    let max_val = bars.iter().map(|b| b.2).max().unwrap_or(1).max(1);
    let grid_lines = 4usize;

    // Horizontal gridlines + Y labels
    for i in 0..=grid_lines {
        let frac = i as f32 / grid_lines as f32;
        let y = plot.bottom() - frac * plot.height();
        painter.line_segment(
            [Pos2::new(plot.left(), y), Pos2::new(plot.right(), y)],
            Stroke::new(1.0_f32, theme::BORDER.gamma_multiply(0.75)),
        );
        let tick_val = ((max_val as f32) * frac).round() as usize;
        painter.text(
            Pos2::new(plot.left() - 6.0, y),
            Align2::RIGHT_CENTER,
            format!("{tick_val}"),
            FontId::proportional(10.5),
            theme::TEXT_MUTED,
        );
    }

    // Bars
    let n = bars.len().max(1);
    let slot_w = plot.width() / n as f32;
    let bar_w = (slot_w * 0.56).clamp(14.0, 52.0);
    let hover_pos = response.hover_pos();
    let mut hovered_bar: Option<(String, usize, Color32)> = None;

    for (idx, (short_label, full_label, val, color)) in bars.iter().enumerate() {
        let center_x = plot.left() + slot_w * (idx as f32 + 0.5);
        let h_frac = *val as f32 / max_val as f32;
        let bar_h = if *val > 0 {
            (h_frac * plot.height()).max(6.0)
        } else {
            2.0
        };

        let bar_rect = Rect::from_min_max(
            Pos2::new(center_x - bar_w * 0.5, plot.bottom() - bar_h),
            Pos2::new(center_x + bar_w * 0.5, plot.bottom()),
        );

        let is_hovered = hover_pos
            .map(|p| {
                p.x >= center_x - slot_w * 0.45
                    && p.x <= center_x + slot_w * 0.45
                    && p.y >= plot.top()
                    && p.y <= plot.bottom()
            })
            .unwrap_or(false);

        if is_hovered {
            hovered_bar = Some((full_label.clone(), *val, *color));
        }

        let fill = if *val == 0 {
            theme::BORDER
        } else if is_hovered {
            color.linear_multiply(1.18)
        } else {
            *color
        };

        painter.rect(
            bar_rect,
            CornerRadius {
                nw: 5,
                ne: 5,
                sw: 1,
                se: 1,
            },
            fill,
            if is_hovered {
                Stroke::new(1.0_f32, theme::TEXT_PRIMARY.gamma_multiply(0.6))
            } else {
                Stroke::NONE
            },
            StrokeKind::Inside,
        );

        // Value label above bar
        if *val > 0 {
            painter.text(
                Pos2::new(center_x, bar_rect.top() - 4.0),
                Align2::CENTER_BOTTOM,
                format!("{val}"),
                FontId::proportional(11.0),
                theme::TEXT_PRIMARY,
            );
        }

        // X-axis label
        painter.text(
            Pos2::new(center_x, plot.bottom() + 6.0),
            Align2::CENTER_TOP,
            short_label,
            FontId::proportional(11.0),
            theme::TEXT_SECONDARY,
        );
    }

    if let Some((label, val, color)) = hovered_bar {
        response.on_hover_ui(|ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("●").color(color));
                ui.label(RichText::new(label).strong());
            });
            ui.label(format!("Số lượng: {val} video"));
        });
    }
}
