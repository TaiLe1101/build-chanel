use std::collections::HashSet;

use chrono::Local;
use eframe::egui::{self, CornerRadius, Margin, RichText, Stroke};

use crate::models::{
    default_publish_time, normalize_hh_mm, AiSkill, AutomationState, EngineCommand, Episode,
    EpisodeStatus, EpisodeVideoFormat, PausedSession, PendingAction, PipelineProgress, PlanRequest,
    SeriesPlan, TikTokCreatorInfo, TikTokPublishMode, TikTokPublishRequest, TikTokPublishResult,
    YouTubePlaylistInfo,
};
use crate::ui::datetime_picker;
use crate::ui::theme::{self, ActionButtonKind, ResponseCursorExt};

const PRIME_TIME_PRESETS: &[&str] = &["07:00", "11:30", "18:00", "19:00", "20:00", "21:00"];

/// Height-bounded horizontal centered row (with optional wrapping onto additional lines)
/// so `Layout::left_to_right(Align::Center)` never expands to the parent's remaining
/// vertical height inside `ui.vertical(...)` or `egui::Grid`.
fn centered_control_row<R>(
    ui: &mut egui::Ui,
    row_h: f32,
    wrap: bool,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::InnerResponse<R> {
    let row_w = ui.available_width().max(0.0);
    let mut layout = egui::Layout::left_to_right(egui::Align::Center);
    if wrap {
        layout = layout.with_main_wrap(true);
    }
    ui.allocate_ui_with_layout(egui::vec2(row_w, row_h), layout, |ui| {
        ui.spacing_mut().interact_size.y = row_h;
        add_contents(ui)
    })
}

/// Single-line horizontal split row where right-aligned widgets are allocated first and
/// left-aligned content receives the remaining width, with both sides sharing the exact
/// same explicit height (`row_h`) and `Align::Center` vertical centerline.
fn centered_split_row(
    ui: &mut egui::Ui,
    row_h: f32,
    add_right: impl FnOnce(&mut egui::Ui),
    add_left: impl FnOnce(&mut egui::Ui),
) {
    let row_w = ui.available_width().max(0.0);
    ui.allocate_ui_with_layout(
        egui::vec2(row_w, row_h),
        egui::Layout::right_to_left(egui::Align::Center),
        |ui| {
            ui.spacing_mut().interact_size.y = row_h;
            add_right(ui);
            let remaining = ui.available_width().max(0.0);
            ui.allocate_ui_with_layout(
                egui::vec2(remaining, row_h),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.spacing_mut().interact_size.y = row_h;
                    ui.set_max_width(remaining);
                    add_left(ui);
                },
            );
        },
    );
}

fn render_time_preset_chips(ui: &mut egui::Ui, value: &mut String, enabled: bool) -> bool {
    let mut changed = false;
    let normalized = normalize_hh_mm(value);
    for &preset in PRIME_TIME_PRESETS {
        let is_active = normalized.as_deref() == Some(preset);
        let (fill, stroke, text_color) = if is_active {
            (
                theme::ACCENT_INDIGO.gamma_multiply(0.24),
                Stroke::new(1.0_f32, theme::ACCENT_INDIGO),
                theme::ACCENT_INDIGO,
            )
        } else {
            (
                theme::BG_CARD_ELEVATED,
                Stroke::new(1.0_f32, theme::BORDER),
                theme::TEXT_SECONDARY,
            )
        };
        let btn = egui::Button::new(RichText::new(preset).monospace().size(11.0).color(text_color))
            .fill(fill)
            .stroke(stroke)
            .corner_radius(CornerRadius::same(5))
            .min_size(egui::vec2(44.0, 24.0));
        if ui.add_enabled(enabled, btn).with_action_cursor().clicked() {
            *value = preset.to_string();
            changed = true;
        }
    }
    changed
}

pub struct PlannerState {
    pub selected_plan_id: Option<String>,
    pub selected_episode_id: Option<String>,
    pub show_new_plan_form: bool,
    pub start_date: String,
    pub plan_request: PlanRequest,
    pub dry_run: bool,
    pub episode_search: String,

    // Content Inspector edit buffers
    loaded_episode_key: Option<(String, String)>,
    edit_title: String,
    edit_scheduled_date: String,
    edit_scheduled_time: String,
    edit_tags_csv: String,
    edit_description: String,
    edit_outline: String,
    edit_script: String,
    edit_dirty: bool,

    // TikTok Direct Post / Inbox UX Modal state
    pub tiktok_modal: TikTokPublishModalState,
    // Confirmation modal before overwriting an already-rendered video format
    pub regenerate_confirm: Option<RegenerateConfirmModal>,
}

#[derive(Debug, Clone)]
pub struct RegenerateConfirmModal {
    pub plan_id: String,
    pub episode_id: String,
    pub episode_index: usize,
    pub episode_title: String,
    pub video_format: EpisodeVideoFormat,
    pub dry_run: bool,
}

#[derive(Debug, Clone, Default)]
pub struct TikTokPublishModalState {
    pub open: bool,
    pub plan_id: String,
    pub episode_id: String,
    pub episode_index: usize,
    pub episode_title: String,
    pub available_16x9: Option<String>,
    pub available_9x16: Option<String>,
    pub selected_video_path: String,
    pub caption: String,
    pub mode: TikTokPublishMode,
    /// Must start as `None` (no pre-selected default) per TikTok Direct Post UX Guidelines.
    pub privacy_level: Option<String>,
    /// Unchecked by default per TikTok Direct Post UX Guidelines.
    pub allow_comment: bool,
    pub allow_duet: bool,
    pub allow_stitch: bool,
    pub music_usage_confirmed: bool,
    pub creator_info: Option<TikTokCreatorInfo>,
    pub loading_creator_info: bool,
    pub publishing: bool,
    pub status_message: Option<(bool, String)>,
}

impl TikTokPublishModalState {
    pub fn open_for_episode(&mut self, plan_id: &str, ep: &Episode) {
        self.open = true;
        self.plan_id = plan_id.to_string();
        self.episode_id = ep.id.clone();
        self.episode_index = ep.index;
        self.episode_title = ep.title.clone();
        self.available_16x9 = if ep.has_existing_video() {
            ep.video_path.clone()
        } else {
            None
        };
        self.available_9x16 = if ep.has_existing_vertical_video() {
            ep.vertical_video_path.clone()
        } else {
            None
        };
        self.selected_video_path = ep.best_tiktok_video_path().unwrap_or("").to_string();
        let hashtags: String = ep
            .tags
            .iter()
            .take(5)
            .map(|t| format!("#{}", t.trim().replace(' ', "")))
            .collect::<Vec<_>>()
            .join(" ");
        self.caption = if hashtags.is_empty() {
            ep.title.clone()
        } else {
            format!("{} {}", ep.title.trim(), hashtags)
        };
        self.mode = TikTokPublishMode::DirectPost;
        // Strict TikTok UX Guidelines: no pre-selected privacy level, interactions off by default.
        self.privacy_level = None;
        self.allow_comment = false;
        self.allow_duet = false;
        self.allow_stitch = false;
        self.music_usage_confirmed = false;
        self.loading_creator_info = true;
        self.publishing = false;
        self.status_message = None;
    }

    pub fn on_creator_info_loaded(&mut self, res: Result<TikTokCreatorInfo, String>) {
        self.loading_creator_info = false;
        match res {
            Ok(info) => {
                if info.comment_disabled {
                    self.allow_comment = false;
                }
                if info.duet_disabled {
                    self.allow_duet = false;
                }
                if info.stitch_disabled {
                    self.allow_stitch = false;
                }
                self.creator_info = Some(info);
            }
            Err(err) => {
                self.status_message = Some((true, err));
            }
        }
    }

    pub fn on_publish_finished(&mut self, res: Result<TikTokPublishResult, String>) {
        self.publishing = false;
        match res {
            Ok(ok) => {
                self.status_message = Some((
                    false,
                    format!(
                        "Đăng TikTok thành công! publish_id={} ({})",
                        ok.publish_id, ok.status_message
                    ),
                ));
            }
            Err(err) => {
                self.status_message = Some((true, err));
            }
        }
    }
}

impl PlannerState {
    pub fn new(initial_dry_run: bool, plans: &[SeriesPlan]) -> Self {
        let selected_plan_id = plans
            .iter()
            .find(|p| p.is_active)
            .or_else(|| plans.first())
            .map(|p| p.id.clone());

        let today_str = Local::now().format("%Y-%m-%d").to_string();

        Self {
            selected_plan_id,
            selected_episode_id: None,
            show_new_plan_form: plans.is_empty(),
            start_date: today_str.clone(),
            plan_request: PlanRequest {
                topic: "Học lập trình Rust từ cơ bản đến nâng cao".to_string(),
                min_episodes: 30,
                min_duration_mins: 3,
                max_duration_mins: 5,
                episodes_per_day: 1,
                start_date: today_str,
                default_publish_time: default_publish_time(),
                language: "Tiếng Việt".to_string(),
                extra_instructions:
                    "Giải thích trực quan, có ví dụ code thực tế, bố cục rõ ràng phù hợp cho người mới học Rust."
                        .to_string(),
            },
            dry_run: initial_dry_run,
            episode_search: String::new(),
            loaded_episode_key: None,
            edit_title: String::new(),
            edit_scheduled_date: String::new(),
            edit_scheduled_time: default_publish_time(),
            edit_tags_csv: String::new(),
            edit_description: String::new(),
            edit_outline: String::new(),
            edit_script: String::new(),
            edit_dirty: false,
            tiktok_modal: TikTokPublishModalState::default(),
            regenerate_confirm: None,
        }
    }

    pub fn select_plan(&mut self, plan_id: String) {
        self.selected_plan_id = Some(plan_id);
        self.selected_episode_id = None;
        self.loaded_episode_key = None;
        self.edit_dirty = false;
    }

    pub fn invalidate_inspector_cache(&mut self) {
        if !self.edit_dirty {
            self.loaded_episode_key = None;
        }
    }

    fn load_episode_into_editor(&mut self, plan_id: &str, ep: &Episode) {
        self.loaded_episode_key = Some((plan_id.to_string(), ep.id.clone()));
        self.edit_title = ep.title.clone();
        self.edit_scheduled_date = ep.scheduled_date.clone();
        self.edit_scheduled_time = ep.effective_scheduled_time();
        self.edit_tags_csv = ep.tags.join(", ");
        self.edit_description = ep.description.clone();
        self.edit_outline = ep.content_outline.clone();
        self.edit_script = ep.narration_script.clone();
        self.edit_dirty = false;
    }
}

#[derive(Debug, Clone)]
pub enum PlannerAction {
    Command(EngineCommand),
    GenerateEpisodeVideo {
        plan_id: String,
        episode_id: String,
        dry_run: bool,
        force_regenerate: bool,
    },
    RegenerateEpisodeOutline {
        plan_id: String,
        episode_id: String,
        dry_run: bool,
    },
    RegenerateEpisodeNarration {
        plan_id: String,
        episode_id: String,
        dry_run: bool,
    },
    UpdateEpisodeSchedule {
        plan_id: String,
        episode_id: String,
        scheduled_date: String,
        scheduled_time: String,
    },
    UpdateEpisodeVideoFormat {
        plan_id: String,
        episode_id: String,
        video_format: EpisodeVideoFormat,
    },
    UpdatePlanPlaylist {
        plan_id: String,
        playlist_id: Option<String>,
    },
    QueryTikTokCreatorInfo,
    PublishEpisodeToTikTok(TikTokPublishRequest),
    SaveEpisode { plan_id: String, episode: Episode },
    DeletePlan(String),
}

pub fn render_planner(
    ui: &mut egui::Ui,
    state: &mut PlannerState,
    plans: &[SeriesPlan],
    skills: &[AiSkill],
    progress: &PipelineProgress,
    pending_actions: &HashSet<PendingAction>,
    paused_session: Option<&PausedSession>,
    youtube_playlists: &[YouTubePlaylistInfo],
) -> Vec<PlannerAction> {
    let mut actions = Vec::new();
    let is_busy = progress.state.is_busy();
    let is_running = progress.state == AutomationState::Running;
    let is_generating = progress.state == AutomationState::GeneratingPlan;
    let active_planning_skills = skills
        .iter()
        .filter(|s| s.enabled && !s.content.trim().is_empty() && s.scope.applies_to_planning())
        .count();
    let active_scripting_skills = skills
        .iter()
        .filter(|s| s.enabled && !s.content.trim().is_empty() && s.scope.applies_to_scripting())
        .count();

    // Ensure selected_plan_id is valid
    if let Some(id) = &state.selected_plan_id {
        if !plans.iter().any(|p| &p.id == id) {
            state.selected_plan_id = plans.first().map(|p| p.id.clone());
            state.selected_episode_id = None;
            state.loaded_episode_key = None;
        }
    } else if let Some(first) = plans.first() {
        state.selected_plan_id = Some(first.id.clone());
    }

    // Header (Row 1: Title + wrapped subtitle, Row 2: Series Selector + Actions)
    ui.label(
        RichText::new(format!(
            "{} Kế hoạch & Tự động hóa",
            egui_phosphor::regular::ROCKET_LAUNCH
        ))
        .size(22.0)
        .strong()
        .color(theme::TEXT_PRIMARY),
    );
    ui.add(
        egui::Label::new(
            RichText::new(
                "Lập kế hoạch hàng loạt bằng Gemini AI, chỉnh sửa nội dung từng tập và chạy tự động render + đăng YouTube.",
            )
            .size(12.5)
            .color(theme::TEXT_SECONDARY),
        )
        .wrap(),
    );

    ui.add_space(6.0);

    ui.horizontal_wrapped(|ui| {
        if !plans.is_empty() {
            let current_name = state
                .selected_plan_id
                .as_deref()
                .and_then(|id| plans.iter().find(|p| p.id == id))
                .map(|p| format!("{} ({}/{})", p.name, p.published_count(), p.episodes.len()))
                .unwrap_or_else(|| "Chọn kế hoạch...".to_string());

            let combo_w = (ui.available_width() - 220.0).clamp(160.0, 340.0);
            egui::ComboBox::from_id_salt("planner_series_selector")
                .width(combo_w)
                .selected_text(current_name)
                .show_ui(ui, |ui| {
                    for plan in plans {
                        let label = format!(
                            "{} ({}/{})",
                            plan.name,
                            plan.published_count(),
                            plan.episodes.len()
                        );
                        let selected = state.selected_plan_id.as_deref() == Some(plan.id.as_str());
                        if ui
                            .selectable_label(selected, label)
                            .with_action_cursor()
                            .clicked()
                        {
                            state.select_plan(plan.id.clone());
                        }
                    }
                })
                .response
                .with_action_cursor();
        }

        if let Some(plan_id) = state.selected_plan_id.clone() {
            if ui
                .add_enabled(
                    !is_busy,
                    theme::secondary_button(format!("{}", egui_phosphor::regular::TRASH)),
                )
                .with_action_cursor()
                .on_hover_text("Xóa kế hoạch đang chọn")
                .clicked()
            {
                actions.push(PlannerAction::DeletePlan(plan_id));
            }
        }

        let toggle_label = if state.show_new_plan_form {
            format!("{} Ẩn form tạo mới", egui_phosphor::regular::CARET_UP)
        } else {
            format!("{} Tạo kế hoạch mới", egui_phosphor::regular::PLUS)
        };
        if ui
            .add(theme::primary_button(toggle_label))
            .with_action_cursor()
            .clicked()
        {
            state.show_new_plan_form = !state.show_new_plan_form;
        }
    });

    ui.add_space(10.0);

    // Collapsible New Plan Creator Card
    if state.show_new_plan_form {
        theme::accent_card_frame(theme::ACCENT_INDIGO).show(ui, |ui| {
            centered_split_row(
                ui,
                24.0,
                |ui| {
                    let (badge_text, badge_color) = if active_planning_skills > 0 {
                        (
                            format!(
                                "{} Đang bật {} AI Skills",
                                egui_phosphor::regular::SPARKLE,
                                active_planning_skills
                            ),
                            theme::ACCENT_PURPLE,
                        )
                    } else {
                        (
                            format!("{} 0 AI Skills", egui_phosphor::regular::SPARKLE),
                            theme::TEXT_MUTED,
                        )
                    };
                    theme::status_pill(ui, &badge_text, badge_color);
                },
                |ui| {
                    ui.add(
                        egui::Label::new(
                            RichText::new(format!(
                                "{} Tạo kế hoạch Series mới bằng Gemini AI",
                                egui_phosphor::fill::SPARKLE
                            ))
                            .size(15.5)
                            .strong()
                            .color(theme::TEXT_PRIMARY),
                        )
                        .truncate(),
                    );
                },
            );
            if is_generating {
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.add(egui::Spinner::new().size(14.0).color(theme::ACCENT_INDIGO));
                    ui.add(
                        egui::Label::new(
                            RichText::new("Gemini đang thiết kế danh sách tập...")
                                .size(12.0)
                                .color(theme::ACCENT_INDIGO),
                        )
                        .wrap(),
                    );
                });
            }

            ui.add_space(8.0);

            egui::Grid::new("new_plan_form_grid")
                .num_columns(2)
                .spacing([12.0, 8.0])
                .min_col_width(145.0)
                .show(ui, |ui| {
                    ui.label(RichText::new("Chủ đề Series").color(theme::TEXT_SECONDARY));
                    ui.add(
                        egui::TextEdit::singleline(&mut state.plan_request.topic)
                            .hint_text("VD: Học lập trình Rust từ cơ bản đến nâng cao")
                            .desired_width(ui.available_width().min(560.0)),
                    )
                    .with_text_cursor();
                    ui.end_row();

                    ui.label(RichText::new("Thông số kế hoạch").color(theme::TEXT_SECONDARY));
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Tối thiểu:");
                        ui.add(
                            egui::DragValue::new(&mut state.plan_request.min_episodes)
                                .range(1..=365)
                                .suffix(" tập"),
                        );
                        ui.add_space(10.0);

                        ui.label("Thời lượng:");
                        ui.add(
                            egui::DragValue::new(&mut state.plan_request.min_duration_mins)
                                .range(1..=60)
                                .suffix(" phút"),
                        );
                        ui.label("–");
                        ui.add(
                            egui::DragValue::new(&mut state.plan_request.max_duration_mins)
                                .range(1..=60)
                                .suffix(" phút"),
                        );
                        if state.plan_request.max_duration_mins < state.plan_request.min_duration_mins
                        {
                            state.plan_request.max_duration_mins =
                                state.plan_request.min_duration_mins;
                        }
                        ui.add_space(10.0);

                        ui.label("Tần suất:");
                        ui.add(
                            egui::DragValue::new(&mut state.plan_request.episodes_per_day)
                                .range(1..=10)
                                .suffix(" tập/ngày"),
                        );
                        ui.add_space(10.0);

                        ui.label("Ngôn ngữ:");
                        ui.add(
                            egui::TextEdit::singleline(&mut state.plan_request.language)
                                .desired_width(110.0),
                        )
                        .with_text_cursor();
                    });
                    ui.end_row();

                    ui.label(RichText::new("Ngày bắt đầu").color(theme::TEXT_SECONDARY));
                    centered_control_row(ui, datetime_picker::CONTROL_HEIGHT, true, |ui| {
                        if datetime_picker::date_picker(
                            ui,
                            "new_plan_start_date",
                            &mut state.start_date,
                            !is_busy,
                        ) {
                            state.plan_request.start_date = state.start_date.clone();
                        }
                        ui.label(
                            RichText::new(format!(
                                "{} Tập #01 bắt đầu từ ngày này, các tập sau tự động +1 ngày/tập",
                                egui_phosphor::regular::INFO
                            ))
                            .size(11.5)
                            .color(theme::TEXT_MUTED),
                        );
                    });
                    ui.end_row();

                    ui.label(
                        RichText::new("Giờ đăng mặc định").color(theme::TEXT_SECONDARY),
                    );
                    centered_control_row(ui, datetime_picker::CONTROL_HEIGHT, true, |ui| {
                        datetime_picker::time_picker(
                            ui,
                            "new_plan_default_publish_time",
                            &mut state.plan_request.default_publish_time,
                            !is_busy,
                        );
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(format!("{} Khung giờ vàng:", egui_phosphor::regular::CLOCK))
                                .size(11.5)
                                .color(theme::TEXT_MUTED),
                        );
                        render_time_preset_chips(
                            ui,
                            &mut state.plan_request.default_publish_time,
                            !is_busy,
                        );
                    });
                    ui.end_row();

                    ui.label(RichText::new("Yêu cầu bổ sung").color(theme::TEXT_SECONDARY));
                    ui.add(
                        egui::TextEdit::multiline(&mut state.plan_request.extra_instructions)
                            .desired_rows(2)
                            .desired_width(ui.available_width().min(560.0))
                            .hint_text("Phong cách trình bày, đối tượng người xem, lưu ý SEO..."),
                    )
                    .with_text_cursor();
                    ui.end_row();
                });

            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                let is_generating_plan = pending_actions.contains(&PendingAction::GeneratePlan)
                    || progress.state == AutomationState::GeneratingPlan;
                let can_submit = !is_busy
                    && !is_generating_plan
                    && !state.plan_request.topic.trim().is_empty();
                if theme::loading_button(
                    ui,
                    can_submit,
                    is_generating_plan,
                    format!(
                        "{} Tạo kế hoạch bằng Gemini",
                        egui_phosphor::fill::SPARKLE
                    ),
                    "Đang tạo kế hoạch...",
                    ActionButtonKind::Primary,
                )
                .clicked()
                {
                    let mut req = state.plan_request.clone();
                    let resolved_start = datetime_picker::format_date(
                        datetime_picker::parse_date_or_today(&state.start_date),
                    );
                    state.start_date = resolved_start.clone();
                    req.start_date = resolved_start;
                    req.default_publish_time = normalize_hh_mm(&req.default_publish_time)
                        .unwrap_or_else(default_publish_time);
                    state.plan_request.start_date = req.start_date.clone();
                    state.plan_request.default_publish_time = req.default_publish_time.clone();
                    actions.push(PlannerAction::Command(EngineCommand::GeneratePlan(req)));
                }
                ui.add(
                    egui::Label::new(
                        RichText::new(
                            "Gemini sẽ tạo đầy đủ tiêu đề, mô tả, tags, lịch đăng và dàn ý nội dung cho từng tập.",
                        )
                        .size(11.5)
                        .color(theme::TEXT_MUTED),
                    )
                    .wrap(),
                );
            });
        });

        ui.add_space(10.0);
    }

    // Selected Plan Workspace
    let Some(plan) = state
        .selected_plan_id
        .as_deref()
        .and_then(|id| plans.iter().find(|p| p.id == id))
    else {
        theme::card_frame().show(ui, |ui| {
            ui.add_space(28.0);
            ui.vertical_centered(|ui| {
                ui.label(
                    RichText::new(egui_phosphor::regular::LIST_CHECKS)
                        .size(36.0)
                        .color(theme::TEXT_MUTED),
                );
                ui.add_space(8.0);
                ui.label(
                    RichText::new("Chưa có kế hoạch nào được chọn")
                        .size(15.0)
                        .strong()
                        .color(theme::TEXT_PRIMARY),
                );
                ui.add(
                    egui::Label::new(
                        RichText::new("Nhập chủ đề ở biểu mẫu phía trên và nhấn \"Tạo kế hoạch bằng Gemini\" để bắt đầu.")
                            .size(12.5)
                            .color(theme::TEXT_SECONDARY),
                    )
                    .wrap(),
                );
            });
            ui.add_space(28.0);
        });
        return actions;
    };

    // Execution Control Bar
    theme::card_frame().show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            let is_auto_loading = pending_actions.contains(&PendingAction::StartAutomation)
                || is_running;
            if theme::loading_button(
                ui,
                !is_busy,
                is_auto_loading,
                format!("{} Bắt đầu tự động", egui_phosphor::fill::PLAY),
                "Đang chạy tự động...",
                ActionButtonKind::Success,
            )
            .on_hover_text(
                "Tự động chỉ tạo & đăng các tập đến lịch hôm nay (tiết kiệm token AI)",
            )
            .clicked()
            {
                actions.push(PlannerAction::Command(EngineCommand::StartAutomation {
                    plan_id: plan.id.clone(),
                    dry_run: state.dry_run,
                }));
            }

            if ui
                .add_enabled(
                    is_busy,
                    theme::danger_button(format!(
                        "{} Tạm dừng",
                        egui_phosphor::fill::PAUSE
                    )),
                )
                .with_action_cursor()
                .on_hover_text(
                    "Dừng ngay sau slide/bước hiện tại và giữ lại toàn bộ cache giọng đọc đã tạo",
                )
                .clicked()
            {
                actions.push(PlannerAction::Command(EngineCommand::PauseAutomation));
            }

            if let Some(ps) = paused_session {
                let is_resuming = pending_actions.contains(&PendingAction::ResumePaused);
                if theme::loading_button(
                    ui,
                    !is_busy,
                    is_resuming,
                    format!(
                        "{} Tiếp tục Tập #{:02}",
                        egui_phosphor::fill::PLAY,
                        ps.episode_index
                    ),
                    "Đang tiếp tục...",
                    ActionButtonKind::Primary,
                )
                .on_hover_text(format!(
                    "Tiếp tục từ bước đã tạm dừng: {} (lúc {}) — dùng lại giọng đọc đã cache",
                    ps.stage_label, ps.paused_at
                ))
                .clicked()
                {
                    actions.push(PlannerAction::Command(EngineCommand::ResumePaused));
                }

                if ui
                    .add_enabled(
                        !is_busy && !is_resuming,
                        theme::secondary_button(format!(
                            "{} Hủy tạm dừng",
                            egui_phosphor::regular::X
                        )),
                    )
                    .with_action_cursor()
                    .on_hover_text("Xóa mốc tạm dừng này (cache giọng đọc đã tạo vẫn được giữ)")
                    .clicked()
                {
                    actions.push(PlannerAction::Command(EngineCommand::ClearPaused));
                }
            }

            ui.add_space(6.0);
            ui.checkbox(&mut state.dry_run, "Chế độ chạy thử (Dry Run)")
                .with_action_cursor()
                .on_hover_text(
                    "Khi bật Dry Run: hệ thống vẫn chạy tạo kịch bản, giọng đọc và render video để kiểm tra nhưng KHÔNG tải lên YouTube thật.",
                );

            ui.add_space(6.0);
            let (skill_badge, skill_color) = if active_scripting_skills > 0 {
                (
                    format!(
                        "{} Đang bật {} AI Skills",
                        egui_phosphor::regular::SPARKLE,
                        active_scripting_skills
                    ),
                    theme::ACCENT_PURPLE,
                )
            } else {
                (
                    format!("{} 0 AI Skills", egui_phosphor::regular::SPARKLE),
                    theme::TEXT_MUTED,
                )
            };
            theme::status_pill(ui, &skill_badge, skill_color);

            theme::status_pill(
                ui,
                &format!(
                    "Hoàn thành: {}/{} ({:.1}%)",
                    plan.published_count(),
                    plan.episodes.len(),
                    plan.completion_pct()
                ),
                theme::ACCENT_EMERALD,
            );
        });

        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(format!(
                    "{} YouTube Playlist:",
                    egui_phosphor::regular::LIST_PLUS
                ))
                .size(12.0)
                .color(theme::TEXT_SECONDARY),
            );

            let current_playlist_id = plan
                .youtube_playlist_id
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let selected_playlist_label = match current_playlist_id {
                None => "— Không thêm vào Playlist —".to_string(),
                Some(pid) => youtube_playlists
                    .iter()
                    .find(|p| p.id == pid)
                    .map(|p| format!("{} ({} video)", p.title, p.item_count))
                    .unwrap_or_else(|| format!("Playlist ID: {pid}")),
            };

            let mut next_playlist_selection: Option<Option<String>> = None;
            egui::ComboBox::from_id_salt(("plan_yt_playlist_combo", &plan.id))
                .width(240.0)
                .selected_text(selected_playlist_label)
                .show_ui(ui, |ui| {
                    if ui
                        .selectable_label(
                            current_playlist_id.is_none(),
                            "— Không thêm vào Playlist —",
                        )
                        .with_action_cursor()
                        .clicked()
                    {
                        next_playlist_selection = Some(None);
                    }
                    for pl in youtube_playlists {
                        let is_sel = current_playlist_id == Some(pl.id.as_str());
                        let label = if pl.privacy_status.is_empty() {
                            format!("{} ({} video)", pl.title, pl.item_count)
                        } else {
                            format!(
                                "{} ({} video · {})",
                                pl.title, pl.item_count, pl.privacy_status
                            )
                        };
                        if ui
                            .selectable_label(is_sel, label)
                            .with_action_cursor()
                            .clicked()
                        {
                            next_playlist_selection = Some(Some(pl.id.clone()));
                        }
                    }
                })
                .response
                .with_action_cursor();

            if let Some(new_pl) = next_playlist_selection {
                if new_pl.as_deref() != current_playlist_id {
                    actions.push(PlannerAction::UpdatePlanPlaylist {
                        plan_id: plan.id.clone(),
                        playlist_id: new_pl,
                    });
                }
            }

            let is_fetching_playlists =
                pending_actions.contains(&PendingAction::FetchYouTubePlaylists);
            if theme::loading_button(
                ui,
                true,
                is_fetching_playlists,
                format!(
                    "{} Tải Playlist",
                    egui_phosphor::regular::ARROWS_CLOCKWISE
                ),
                "Đang tải Playlist...",
                ActionButtonKind::Secondary,
            )
            .on_hover_text(
                "Tải danh sách YouTube Playlist của kênh đã kết nối (cần cấp quyền youtube.force-ssl trong Cài đặt -> Kết nối YouTube)",
            )
            .clicked()
            {
                actions.push(PlannerAction::Command(EngineCommand::FetchYouTubePlaylists));
            }
        });

        if let Some(ps) = paused_session {
            if !is_busy {
                ui.add_space(6.0);
                egui::Frame::new()
                    .fill(theme::ACCENT_AMBER.gamma_multiply(0.10))
                    .stroke(Stroke::new(
                        1.0_f32,
                        theme::ACCENT_AMBER.gamma_multiply(0.40),
                    ))
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(Margin::symmetric(10, 6))
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                RichText::new(egui_phosphor::regular::PAUSE_CIRCLE)
                                    .color(theme::ACCENT_AMBER),
                            );
                            ui.label(
                                RichText::new(format!(
                                    "Đang tạm dừng Tập #{:02} — {} (lúc {}). Bấm \"Tiếp tục Tập #{:02}\" để chạy tiếp từ dữ liệu đã cache.",
                                    ps.episode_index, ps.stage_label, ps.paused_at, ps.episode_index
                                ))
                                .size(11.5)
                                .color(theme::TEXT_SECONDARY),
                            );
                        });
                    });
            }
        }

        if is_busy || progress.state == AutomationState::Paused {
            ui.add_space(8.0);
            let bar_color = theme::automation_state_color(&progress.state);
            let ep_prefix = progress
                .current_episode_index
                .map(|idx| format!("Tập #{idx} — "))
                .unwrap_or_default();
            ui.add(
                egui::ProgressBar::new(progress.step_progress.clamp(0.0, 1.0))
                    .desired_height(16.0)
                    .fill(bar_color)
                    .animate(is_busy)
                    .text(format!("{ep_prefix}{}", progress.current_step)),
            );
        }
    });

    ui.add_space(10.0);

    // Ensure a default selected episode exists
    if state.selected_episode_id.is_none() {
        if let Some(first_ep) = plan.episodes.first() {
            state.selected_episode_id = Some(first_ep.id.clone());
        }
    } else if let Some(ep_id) = &state.selected_episode_id {
        if !plan.episodes.iter().any(|e| &e.id == ep_id) {
            state.selected_episode_id = plan.episodes.first().map(|e| e.id.clone());
            state.loaded_episode_key = None;
        }
    }

    // Split View: Episode List (left) + Content Inspector (right)
    let avail = ui.available_size();
    let list_width = (avail.x * 0.44).clamp(300.0, 520.0);
    let inspector_width = (avail.x - list_width - 10.0).max(280.0);
    let split_height = avail.y.max(360.0);

    ui.horizontal_top(|ui| {
        // Left: Episode List
        ui.allocate_ui_with_layout(
            egui::vec2(list_width, split_height),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                theme::card_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.set_min_height(split_height - 4.0);
                    let header_w = ui.available_width().max(0.0);
                    let search_outer_w = (header_w - 165.0)
                        .clamp(110.0, 180.0)
                        .min((header_w - 110.0).max(96.0));
                    centered_split_row(
                        ui,
                        datetime_picker::CONTROL_HEIGHT,
                        |ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut state.episode_search)
                                    .hint_text("Lọc tập...")
                                    .desired_width((search_outer_w - 12.0).max(80.0))
                                    .margin(Margin::symmetric(6, 4))
                                    .vertical_align(egui::Align::Center),
                            )
                            .with_text_cursor();
                        },
                        |ui| {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(format!(
                                        "{} Danh sách tập ({})",
                                        egui_phosphor::regular::LIST_NUMBERS,
                                        plan.episodes.len()
                                    ))
                                    .size(14.5)
                                    .strong()
                                    .color(theme::TEXT_PRIMARY),
                                )
                                .truncate(),
                            );
                        },
                    );
                    ui.add_space(8.0);

                    let q = state.episode_search.trim().to_lowercase();
                    egui::ScrollArea::vertical()
                        .id_salt("planner_episode_list_scroll")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            for ep in &plan.episodes {
                                if !q.is_empty()
                                    && !ep.title.to_lowercase().contains(&q)
                                    && !ep.scheduled_date.to_lowercase().contains(&q)
                                    && !ep.scheduled_time.to_lowercase().contains(&q)
                                    && !format!("#{}", ep.index).contains(&q)
                                {
                                    continue;
                                }

                                let is_selected =
                                    state.selected_episode_id.as_deref() == Some(ep.id.as_str());
                                let status_color = theme::episode_status_color(ep.status);
                                let bg = if is_selected {
                                    theme::ACCENT_INDIGO.gamma_multiply(0.20)
                                } else {
                                    theme::BG_CARD_ELEVATED
                                };
                                let border = if is_selected {
                                    theme::ACCENT_INDIGO
                                } else {
                                    theme::BORDER
                                };

                                let has_video = ep.has_existing_video();
                                let has_any_video = ep.has_any_existing_video();
                                let mut action_btn_disabled_hovered = false;
                                let mut child_control_hovered = false;
                                let card_resp = egui::Frame::new()
                                    .fill(bg)
                                    .stroke(Stroke::new(1.0_f32, border))
                                    .corner_radius(CornerRadius::same(7))
                                    .inner_margin(Margin::symmetric(10, 8))
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        // Row 1: Right-aligned status pill first, then #index + duration
                                        centered_split_row(
                                            ui,
                                            22.0,
                                            |ui| {
                                                theme::status_pill(
                                                    ui,
                                                    theme::episode_status_vi(ep.status),
                                                    status_color,
                                                );
                                            },
                                            |ui| {
                                                ui.spacing_mut().item_spacing.x = 6.0;
                                                ui.label(
                                                    RichText::new(format!("#{:02}", ep.index))
                                                        .monospace()
                                                        .strong()
                                                        .color(theme::ACCENT_INDIGO),
                                                );
                                                ui.label(
                                                    RichText::new(format!(
                                                        "•  {:.0} phút",
                                                        ep.target_duration_mins
                                                    ))
                                                    .size(11.5)
                                                    .color(theme::TEXT_SECONDARY),
                                                );
                                                if ep.index == 1 {
                                                    ui.label(
                                                        RichText::new(format!(
                                                            "{} Mốc timeline",
                                                            egui_phosphor::regular::LINK
                                                        ))
                                                        .size(11.0)
                                                        .color(theme::ACCENT_SKY),
                                                    )
                                                    .on_hover_text(
                                                        "Đổi ngày/giờ của Tập #01 sẽ tự động cập nhật lại lịch của toàn bộ các tập sau (+1 ngày/tập).",
                                                    );
                                                }
                                            },
                                        );

                                        ui.add_space(4.0);

                                        // Row 2: Full readable wrapped episode title
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(&ep.title)
                                                    .strong()
                                                    .size(13.0)
                                                    .color(theme::TEXT_PRIMARY),
                                            )
                                            .wrap(),
                                        );

                                        ui.add_space(5.0);

                                        // Row 3: Inline Date & Time Pickers
                                        let schedule_editable =
                                            !is_busy && ep.status != EpisodeStatus::Published;
                                        let mut row_date = ep.scheduled_date.clone();
                                        let mut row_time = ep.effective_scheduled_time();
                                        let mut date_changed = false;
                                        let mut time_changed = false;

                                        let sched_row_resp = ui
                                            .allocate_ui_with_layout(
                                                egui::vec2(
                                                    ui.available_width().max(0.0),
                                                    datetime_picker::CONTROL_HEIGHT,
                                                ),
                                                egui::Layout::left_to_right(egui::Align::Center),
                                                |ui| {
                                                    ui.spacing_mut().interact_size.y =
                                                        datetime_picker::CONTROL_HEIGHT;
                                                    ui.spacing_mut().item_spacing.x = 6.0;
                                                    date_changed = datetime_picker::date_picker(
                                                        ui,
                                                        ("ep_row_date", &plan.id, &ep.id),
                                                        &mut row_date,
                                                        schedule_editable,
                                                    );
                                                    time_changed = datetime_picker::time_picker(
                                                        ui,
                                                        ("ep_row_time", &plan.id, &ep.id),
                                                        &mut row_time,
                                                        schedule_editable,
                                                    );
                                                },
                                            )
                                            .response;
                                        if ep.index == 1 {
                                            sched_row_resp.clone().on_hover_text(
                                                "Đổi ngày/giờ của Tập #01 sẽ tự động dời lịch toàn bộ series (+1 ngày/tập).",
                                            );
                                        }
                                        if sched_row_resp.contains_pointer() {
                                            child_control_hovered = true;
                                            if !schedule_editable {
                                                action_btn_disabled_hovered = true;
                                            }
                                        }
                                        if date_changed || time_changed {
                                            actions.push(PlannerAction::UpdateEpisodeSchedule {
                                                plan_id: plan.id.clone(),
                                                episode_id: ep.id.clone(),
                                                scheduled_date: row_date,
                                                scheduled_time: row_time,
                                            });
                                        }

                                        ui.add_space(6.0);

                                        // Row 3b: Per-episode video format selector (16:9 / 9:16 / Both)
                                        let mut chosen_format = ep.video_format;
                                        let format_row_resp = centered_control_row(ui, 24.0, false, |ui| {
                                            ui.spacing_mut().item_spacing.x = 6.0;
                                            ui.label(
                                                RichText::new(format!(
                                                    "{} Định dạng:",
                                                    egui_phosphor::regular::FRAME_CORNERS
                                                ))
                                                .size(11.0)
                                                .color(theme::TEXT_SECONDARY),
                                            );
                                            egui::ComboBox::from_id_salt((
                                                "ep_row_format",
                                                &plan.id,
                                                &ep.id,
                                            ))
                                            .width(120.0)
                                            .selected_text(chosen_format.short_label())
                                            .show_ui(ui, |ui| {
                                                for &fmt in EpisodeVideoFormat::all() {
                                                    if ui
                                                        .selectable_label(
                                                            chosen_format == fmt,
                                                            fmt.label(),
                                                        )
                                                        .with_action_cursor()
                                                        .clicked()
                                                    {
                                                        chosen_format = fmt;
                                                    }
                                                }
                                            })
                                            .response
                                            .with_action_cursor();
                                            if ep.has_existing_video() {
                                                theme::status_pill(
                                                    ui,
                                                    "16:9 OK",
                                                    theme::ACCENT_SKY,
                                                );
                                            }
                                            if ep.has_existing_vertical_video() {
                                                theme::status_pill(
                                                    ui,
                                                    "9:16 OK",
                                                    theme::ACCENT_AMBER,
                                                );
                                            }
                                        });
                                        if format_row_resp.response.contains_pointer() {
                                            child_control_hovered = true;
                                        }
                                        if chosen_format != ep.video_format && !is_busy {
                                            actions.push(PlannerAction::UpdateEpisodeVideoFormat {
                                                plan_id: plan.id.clone(),
                                                episode_id: ep.id.clone(),
                                                video_format: chosen_format,
                                            });
                                        }

                                        ui.add_space(6.0);

                                        // Row 4: Action buttons (wrapped so they never collide)
                                        let has_selected_format = ep.has_required_videos();
                                        let fmt_short = ep.video_format.short_label();
                                        let action_row_resp = ui.horizontal_wrapped(|ui| {
                                            let (gen_label, gen_tooltip) = if has_selected_format {
                                                (
                                                    format!(
                                                        "{} Tạo lại {}",
                                                        egui_phosphor::regular::FILM_STRIP,
                                                        fmt_short
                                                    ),
                                                    format!(
                                                        "Video định dạng {} đã tồn tại — bấm để xác nhận tạo lại (giữ nguyên định dạng còn lại)",
                                                        fmt_short
                                                    ),
                                                )
                                            } else {
                                                (
                                                    format!(
                                                        "{} Tạo video {}",
                                                        egui_phosphor::regular::FILM_STRIP,
                                                        fmt_short
                                                    ),
                                                    format!(
                                                        "Tạo mới video định dạng {} (không xóa hay ghi đè video định dạng khác đã có)",
                                                        fmt_short
                                                    ),
                                                )
                                            };
                                            let ep_gen_loading = pending_actions
                                                .contains(&PendingAction::GenerateEpisodeVideo(
                                                    ep.id.clone(),
                                                ));
                                            let ep_run_loading = pending_actions
                                                .contains(&PendingAction::RunSingleEpisode(
                                                    ep.id.clone(),
                                                ));
                                            let gen_resp = theme::loading_button(
                                                ui,
                                                !is_busy && !ep_run_loading,
                                                ep_gen_loading,
                                                gen_label,
                                                "Đang tạo video...",
                                                ActionButtonKind::CompactSky,
                                            )
                                            .on_hover_text(gen_tooltip);
                                            if (!gen_resp.enabled() || ep_gen_loading)
                                                && gen_resp.contains_pointer()
                                            {
                                                action_btn_disabled_hovered = true;
                                            }
                                            if gen_resp.clicked() {
                                                if has_selected_format {
                                                    state.regenerate_confirm =
                                                        Some(RegenerateConfirmModal {
                                                            plan_id: plan.id.clone(),
                                                            episode_id: ep.id.clone(),
                                                            episode_index: ep.index,
                                                            episode_title: ep.title.clone(),
                                                            video_format: ep.video_format,
                                                            dry_run: state.dry_run,
                                                        });
                                                } else {
                                                    actions.push(
                                                        PlannerAction::GenerateEpisodeVideo {
                                                            plan_id: plan.id.clone(),
                                                            episode_id: ep.id.clone(),
                                                            dry_run: state.dry_run,
                                                            force_regenerate: false,
                                                        },
                                                    );
                                                }
                                            }

                                            let (run_label, run_tooltip) = if has_video {
                                                (
                                                    format!(
                                                        "{} Đăng ngay",
                                                        egui_phosphor::regular::UPLOAD_SIMPLE
                                                    ),
                                                    "Video đã có sẵn — chỉ đăng video này lên YouTube",
                                                )
                                            } else {
                                                (
                                                    format!(
                                                        "{} Chạy tập",
                                                        egui_phosphor::fill::PLAY
                                                    ),
                                                    "Tạo video (nếu chưa có) và đăng lên YouTube",
                                                )
                                            };
                                            let run_resp = theme::loading_button(
                                                ui,
                                                !is_busy && !ep_gen_loading,
                                                ep_run_loading,
                                                run_label,
                                                "Đang chạy tập...",
                                                ActionButtonKind::CompactNeutral,
                                            )
                                            .on_hover_text(run_tooltip);
                                            if (!run_resp.enabled() || ep_run_loading)
                                                && run_resp.contains_pointer()
                                            {
                                                action_btn_disabled_hovered = true;
                                            }
                                            if run_resp.clicked() {
                                                actions.push(PlannerAction::Command(
                                                    EngineCommand::RunSingleEpisode {
                                                        plan_id: plan.id.clone(),
                                                        episode_id: ep.id.clone(),
                                                        dry_run: state.dry_run,
                                                    },
                                                ));
                                            }

                                            if has_any_video {
                                                let tt_resp = ui
                                                    .add_enabled(
                                                        !is_busy,
                                                        egui::Button::new(
                                                            RichText::new(format!(
                                                                "{} TikTok",
                                                                egui_phosphor::fill::TIKTOK_LOGO
                                                            ))
                                                            .size(11.0)
                                                            .color(theme::ACCENT_AMBER),
                                                        )
                                                        .fill(theme::BG_CARD)
                                                        .stroke(Stroke::new(
                                                            1.0_f32,
                                                            theme::ACCENT_AMBER.gamma_multiply(0.5),
                                                        ))
                                                        .corner_radius(CornerRadius::same(5)),
                                                    )
                                                    .with_action_cursor()
                                                    .on_hover_text(
                                                        "Mở khung đăng TikTok (Direct Post / Inbox Draft chuẩn TikTok UX)",
                                                    );
                                                if !tt_resp.enabled() && tt_resp.contains_pointer() {
                                                    action_btn_disabled_hovered = true;
                                                }
                                                if tt_resp.clicked() {
                                                    state.tiktok_modal.open_for_episode(&plan.id, ep);
                                                    actions.push(
                                                        PlannerAction::QueryTikTokCreatorInfo,
                                                    );
                                                }
                                            }
                                        })
                                        .response;
                                        if action_row_resp.contains_pointer() {
                                            child_control_hovered = true;
                                        }
                                    })
                                    .response;

                                let popup_open = ui.memory(|m| m.any_popup_open());
                                if action_btn_disabled_hovered {
                                    ui.ctx().set_cursor_icon(egui::CursorIcon::NotAllowed);
                                } else if !child_control_hovered
                                    && !popup_open
                                    && card_resp.contains_pointer()
                                {
                                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                    if ui.input(|i| i.pointer.primary_clicked()) {
                                        state.selected_episode_id = Some(ep.id.clone());
                                        state.load_episode_into_editor(&plan.id, ep);
                                    }
                                }
                                ui.add_space(5.0);
                            }
                        });
                });
            },
        );

        ui.add_space(6.0);

        // Right: Episode Content Inspector
        ui.allocate_ui_with_layout(
            egui::vec2(inspector_width, split_height),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                theme::card_frame().show(ui, |ui| {
                    ui.set_min_height(split_height - 4.0);

                    let selected_ep = state
                        .selected_episode_id
                        .as_deref()
                        .and_then(|id| plan.episodes.iter().find(|e| e.id == id));

                    let Some(ep) = selected_ep else {
                        ui.centered_and_justified(|ui| {
                            ui.add(
                                egui::Label::new(
                                    RichText::new("Chọn một tập ở danh sách bên trái để xem và chỉnh sửa chi tiết.")
                                        .color(theme::TEXT_MUTED),
                                )
                                .wrap(),
                            );
                        });
                        return;
                    };

                    // Sync editor buffers when selection changes or engine updates an unmodified episode
                    let expected_key = (plan.id.clone(), ep.id.clone());
                    if state.loaded_episode_key.as_ref() != Some(&expected_key) {
                        state.load_episode_into_editor(&plan.id, ep);
                    }

                    // Inspector Header (Save button right-first so it never collides with title/status)
                    let has_video = ep.has_existing_video();
                    let has_thumbnail = ep.has_existing_thumbnail();
                    let has_narration = ep.has_generated_content();
                    centered_split_row(
                        ui,
                        28.0,
                        |ui| {
                            if ui
                                .add(theme::primary_button(format!(
                                    "{} Lưu chỉnh sửa",
                                    egui_phosphor::regular::FLOPPY_DISK
                                )))
                                .with_action_cursor()
                                .clicked()
                            {
                                let mut updated = ep.clone();
                                updated.title = state.edit_title.trim().to_string();
                                updated.scheduled_date =
                                    state.edit_scheduled_date.trim().to_string();
                                let normalized_time = normalize_hh_mm(&state.edit_scheduled_time)
                                    .unwrap_or_else(|| ep.effective_scheduled_time());
                                state.edit_scheduled_time = normalized_time.clone();
                                updated.scheduled_time = normalized_time;
                                updated.tags = state
                                    .edit_tags_csv
                                    .split(',')
                                    .map(|s| s.trim().to_string())
                                    .filter(|s| !s.is_empty())
                                    .collect();
                                updated.description = state.edit_description.clone();
                                updated.content_outline = state.edit_outline.clone();
                                updated.narration_script = state.edit_script.clone();
                                state.edit_dirty = false;
                                actions.push(PlannerAction::SaveEpisode {
                                    plan_id: plan.id.clone(),
                                    episode: updated,
                                });
                            }
                        },
                        |ui| {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(
                                    RichText::new(format!(
                                        "{} Chi tiết Tập #{:02}",
                                        egui_phosphor::regular::NOTE_PENCIL,
                                        ep.index
                                    ))
                                    .size(15.0)
                                    .strong()
                                    .color(theme::TEXT_PRIMARY),
                                );
                                theme::status_pill(
                                    ui,
                                    theme::episode_status_vi(ep.status),
                                    theme::episode_status_color(ep.status),
                                );
                            });
                        },
                    );

                    ui.add_space(6.0);
                    let has_selected_format = ep.has_required_videos();
                    let has_vertical_video = ep.has_existing_vertical_video();
                    let fmt_short = ep.video_format.short_label();
                    ui.horizontal_wrapped(|ui| {
                        let (gen_label, gen_tooltip) = if has_selected_format {
                            (
                                format!(
                                    "{} Tạo lại video {}",
                                    egui_phosphor::regular::FILM_STRIP,
                                    fmt_short
                                ),
                                format!(
                                    "Video định dạng {} đã tồn tại — bấm để xác nhận tạo lại (giữ nguyên định dạng còn lại)",
                                    fmt_short
                                ),
                            )
                        } else {
                            (
                                format!(
                                    "{} Tạo video {}",
                                    egui_phosphor::regular::FILM_STRIP,
                                    fmt_short
                                ),
                                format!(
                                    "Tạo mới video định dạng {} để xem trước (không xóa/ghi đè định dạng khác đã có)",
                                    fmt_short
                                ),
                            )
                        };
                        let inspector_gen_loading = pending_actions
                            .contains(&PendingAction::GenerateEpisodeVideo(ep.id.clone()));
                        if theme::loading_button(
                            ui,
                            !is_busy,
                            inspector_gen_loading,
                            gen_label,
                            "Đang tạo video...",
                            ActionButtonKind::Secondary,
                        )
                        .on_hover_text(gen_tooltip)
                        .clicked()
                        {
                            if has_selected_format {
                                state.regenerate_confirm = Some(RegenerateConfirmModal {
                                    plan_id: plan.id.clone(),
                                    episode_id: ep.id.clone(),
                                    episode_index: ep.index,
                                    episode_title: ep.title.clone(),
                                    video_format: ep.video_format,
                                    dry_run: state.dry_run,
                                });
                            } else {
                                actions.push(PlannerAction::GenerateEpisodeVideo {
                                    plan_id: plan.id.clone(),
                                    episode_id: ep.id.clone(),
                                    dry_run: state.dry_run,
                                    force_regenerate: false,
                                });
                            }
                        }

                        if has_video {
                            if let Some(vpath) = ep.video_path.as_deref() {
                                if ui
                                    .add(theme::secondary_button(format!(
                                        "{} Xem 16:9",
                                        egui_phosphor::regular::PLAY_CIRCLE
                                    )))
                                    .with_action_cursor()
                                    .on_hover_text("Mở file video ngang 16:9 (YouTube) đã tạo")
                                    .clicked()
                                {
                                    let _ = open::that(vpath);
                                }
                            }
                        }

                        if has_vertical_video {
                            if let Some(vpath) = ep.vertical_video_path.as_deref() {
                                if ui
                                    .add(theme::secondary_button(format!(
                                        "{} Xem 9:16",
                                        egui_phosphor::regular::PLAY_CIRCLE
                                    )))
                                    .with_action_cursor()
                                    .on_hover_text("Mở file video dọc 9:16 (TikTok / Shorts) đã tạo")
                                    .clicked()
                                {
                                    let _ = open::that(vpath);
                                }
                            }
                        }

                        if ui
                            .add_enabled(
                                has_thumbnail,
                                theme::secondary_button(format!(
                                    "{} Xem thumbnail",
                                    egui_phosphor::regular::IMAGE
                                )),
                            )
                            .with_action_cursor()
                            .on_hover_text(if has_thumbnail {
                                "Mở ảnh thumbnail 1280x720 đã tạo để kiểm tra trước khi đăng"
                            } else {
                                "Chưa có thumbnail — tạo video để tự động sinh ảnh thumbnail 1280x720"
                            })
                            .clicked()
                        {
                            if let Some(tpath) = ep.thumbnail_path.as_deref() {
                                let _ = open::that(tpath);
                            }
                        }

                        let (run_label, run_tooltip) = if has_video {
                            (
                                format!(
                                    "{} Đăng video này",
                                    egui_phosphor::regular::UPLOAD_SIMPLE
                                ),
                                "Video đã có sẵn — bỏ qua bước gọi AI & render, đăng thẳng lên YouTube",
                            )
                        } else {
                            (
                                format!("{} Chạy tập này", egui_phosphor::fill::PLAY),
                                "Tạo kịch bản, render video (nếu chưa có) và đăng lên YouTube",
                            )
                        };
                        if ui
                            .add_enabled(!is_busy, theme::success_button(run_label))
                            .with_action_cursor()
                            .on_hover_text(run_tooltip)
                            .clicked()
                        {
                            actions.push(PlannerAction::Command(
                                EngineCommand::RunSingleEpisode {
                                    plan_id: plan.id.clone(),
                                    episode_id: ep.id.clone(),
                                    dry_run: state.dry_run,
                                },
                            ));
                        }
                    });

                    ui.add_space(8.0);
                    ui.separator();
                    ui.add_space(6.0);

                    egui::ScrollArea::vertical()
                        .id_salt("planner_inspector_scroll")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            // Error Banner if Failed
                            if let Some(err) = &ep.error_message {
                                if !err.trim().is_empty() {
                                    egui::Frame::new()
                                        .fill(theme::ACCENT_ROSE.gamma_multiply(0.16))
                                        .stroke(Stroke::new(
                                            1.0_f32,
                                            theme::ACCENT_ROSE.gamma_multiply(0.55),
                                        ))
                                        .corner_radius(CornerRadius::same(7))
                                        .inner_margin(Margin::symmetric(10, 7))
                                        .show(ui, |ui| {
                                            ui.horizontal_wrapped(|ui| {
                                                ui.label(
                                                    RichText::new(format!(
                                                        "{} Lỗi gần nhất:",
                                                        egui_phosphor::fill::WARNING_CIRCLE
                                                    ))
                                                    .strong()
                                                    .color(theme::ACCENT_ROSE),
                                                );
                                                ui.add(
                                                    egui::Label::new(
                                                        RichText::new(err)
                                                            .color(theme::TEXT_PRIMARY)
                                                            .size(12.0),
                                                    )
                                                    .wrap()
                                                    .selectable(true),
                                                );
                                            });
                                        });
                                    ui.add_space(8.0);
                                }
                            }

                            // Output Video & YouTube Link Bar
                            if ep.video_path.is_some() || ep.youtube_url.is_some() {
                                egui::Frame::new()
                                    .fill(theme::BG_CARD_ELEVATED)
                                    .stroke(Stroke::new(1.0_f32, theme::BORDER))
                                    .corner_radius(CornerRadius::same(7))
                                    .inner_margin(Margin::symmetric(10, 7))
                                    .show(ui, |ui| {
                                        if let Some(vpath) = &ep.video_path {
                                            ui.horizontal_wrapped(|ui| {
                                                ui.label(
                                                    RichText::new(format!(
                                                        "{} File video:",
                                                        egui_phosphor::regular::FILM_STRIP
                                                    ))
                                                    .size(12.0)
                                                    .color(theme::TEXT_SECONDARY),
                                                );
                                                ui.add(
                                                    egui::Label::new(
                                                        RichText::new(vpath)
                                                            .monospace()
                                                            .size(11.5)
                                                            .color(theme::TEXT_PRIMARY),
                                                    )
                                                    .wrap()
                                                    .selectable(true),
                                                );
                                                if ui
                                                    .small_button(format!(
                                                        "{} Mở",
                                                        egui_phosphor::regular::ARROW_SQUARE_OUT
                                                    ))
                                                    .with_action_cursor()
                                                    .clicked()
                                                {
                                                    let _ = open::that(vpath);
                                                }
                                            });
                                        }
                                        if let Some(url) = &ep.youtube_url {
                                            ui.horizontal_wrapped(|ui| {
                                                ui.label(
                                                    RichText::new(format!(
                                                        "{} YouTube:",
                                                        egui_phosphor::fill::YOUTUBE_LOGO
                                                    ))
                                                    .size(12.0)
                                                    .color(theme::ACCENT_YOUTUBE),
                                                );
                                                ui.hyperlink_to(
                                                    RichText::new(url)
                                                        .size(12.0)
                                                        .color(theme::ACCENT_PRIMARY),
                                                    url,
                                                )
                                                .with_action_cursor();
                                            });
                                        }
                                    });
                                ui.add_space(8.0);
                            }

                            let field_w = ui.available_width() - 8.0;

                            ui.label(
                                RichText::new("Tiêu đề video (Title)")
                                    .size(12.0)
                                    .color(theme::TEXT_SECONDARY),
                            );
                            if ui
                                .add(
                                    egui::TextEdit::singleline(&mut state.edit_title)
                                        .desired_width(field_w),
                                )
                                .with_text_cursor()
                                .changed()
                            {
                                state.edit_dirty = true;
                            }
                            ui.add_space(8.0);

                            let inspector_schedule_editable =
                                !is_busy && ep.status != EpisodeStatus::Published;
                            ui.horizontal_top(|ui| {
                                ui.vertical(|ui| {
                                    ui.label(
                                        RichText::new("Ngày đăng")
                                            .size(12.0)
                                            .color(theme::TEXT_SECONDARY),
                                    );
                                    if datetime_picker::date_picker(
                                        ui,
                                        ("inspector_date", &plan.id, &ep.id),
                                        &mut state.edit_scheduled_date,
                                        inspector_schedule_editable,
                                    ) {
                                        state.edit_dirty = true;
                                    }
                                });
                                ui.add_space(10.0);
                                ui.vertical(|ui| {
                                    ui.label(
                                        RichText::new(format!(
                                            "{} Giờ đăng",
                                            egui_phosphor::regular::CLOCK
                                        ))
                                        .size(12.0)
                                        .color(theme::TEXT_SECONDARY),
                                    );
                                    centered_control_row(
                                        ui,
                                        datetime_picker::CONTROL_HEIGHT,
                                        true,
                                        |ui| {
                                            if datetime_picker::time_picker(
                                                ui,
                                                ("inspector_time", &plan.id, &ep.id),
                                                &mut state.edit_scheduled_time,
                                                inspector_schedule_editable,
                                            ) {
                                                state.edit_dirty = true;
                                            }
                                            if render_time_preset_chips(
                                                ui,
                                                &mut state.edit_scheduled_time,
                                                inspector_schedule_editable,
                                            ) {
                                                state.edit_dirty = true;
                                            }
                                        },
                                    );
                                });
                            });
                            if ep.index == 1 {
                                ui.add_space(3.0);
                                ui.label(
                                    RichText::new(format!(
                                        "{} Lưu ý: Khi lưu thay đổi ngày/giờ của Tập #01, toàn bộ các tập sau sẽ tự động dời lịch (+1 ngày/tập).",
                                        egui_phosphor::regular::INFO
                                    ))
                                    .size(11.0)
                                    .color(theme::ACCENT_SKY),
                                );
                            }
                            ui.add_space(8.0);

                            ui.label(
                                RichText::new("Thẻ SEO (Tags, cách nhau dấu phẩy)")
                                    .size(12.0)
                                    .color(theme::TEXT_SECONDARY),
                            );
                            if ui
                                .add(
                                    egui::TextEdit::singleline(&mut state.edit_tags_csv)
                                        .desired_width(field_w),
                                )
                                .with_text_cursor()
                                .changed()
                            {
                                state.edit_dirty = true;
                            }
                            ui.add_space(8.0);

                            ui.label(
                                RichText::new("Mô tả YouTube (Description)")
                                    .size(12.0)
                                    .color(theme::TEXT_SECONDARY),
                            );
                            if ui
                                .add(
                                    egui::TextEdit::multiline(&mut state.edit_description)
                                        .desired_rows(3)
                                        .desired_width(field_w),
                                )
                                .with_text_cursor()
                                .changed()
                            {
                                state.edit_dirty = true;
                            }
                            ui.add_space(8.0);

                            centered_split_row(
                                ui,
                                24.0,
                                |ui| {
                                    let outline_loading = pending_actions
                                        .contains(&PendingAction::RegenerateOutline(ep.id.clone()));
                                    if theme::loading_button(
                                        ui,
                                        !is_busy,
                                        outline_loading,
                                        format!(
                                            "{} Sinh lại content",
                                            egui_phosphor::regular::ARROWS_CLOCKWISE
                                        ),
                                        "Đang sinh content...",
                                        ActionButtonKind::CompactSky,
                                    )
                                    .on_hover_text(
                                        "Gọi AI sinh lại dàn ý nội dung tập (không ghi đè kịch bản thuyết minh)",
                                    )
                                    .clicked()
                                    {
                                        state.edit_dirty = false;
                                        state.loaded_episode_key = None;
                                        actions.push(PlannerAction::RegenerateEpisodeOutline {
                                            plan_id: plan.id.clone(),
                                            episode_id: ep.id.clone(),
                                            dry_run: state.dry_run,
                                        });
                                    }
                                },
                                |ui| {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(
                                                "Nội dung tập để tạo video (Content Outline)",
                                            )
                                            .size(12.0)
                                            .strong()
                                            .color(theme::ACCENT_INDIGO),
                                        )
                                        .truncate(),
                                    );
                                },
                            );
                            ui.add_space(4.0);
                            if ui
                                .add(
                                    egui::TextEdit::multiline(&mut state.edit_outline)
                                        .desired_rows(5)
                                        .desired_width(field_w),
                                )
                                .with_text_cursor()
                                .changed()
                            {
                                state.edit_dirty = true;
                            }
                            ui.add_space(8.0);

                            centered_split_row(
                                ui,
                                24.0,
                                |ui| {
                                    let script_loading = pending_actions
                                        .contains(&PendingAction::RegenerateNarration(
                                            ep.id.clone(),
                                        ));
                                    if theme::loading_button(
                                        ui,
                                        !is_busy,
                                        script_loading,
                                        format!(
                                            "{} Sinh lại kịch bản",
                                            egui_phosphor::regular::SPARKLE
                                        ),
                                        "Đang sinh kịch bản...",
                                        ActionButtonKind::CompactSky,
                                    )
                                    .on_hover_text(
                                        "Gọi AI sinh lại kịch bản thuyết minh & slides mới (khi đã có, Tạo video sẽ giữ nguyên không gọi AI lại)",
                                    )
                                    .clicked()
                                    {
                                        state.edit_dirty = false;
                                        state.loaded_episode_key = None;
                                        actions.push(PlannerAction::RegenerateEpisodeNarration {
                                            plan_id: plan.id.clone(),
                                            episode_id: ep.id.clone(),
                                            dry_run: state.dry_run,
                                        });
                                    }
                                    if has_narration {
                                        theme::status_pill(
                                            ui,
                                            &format!(
                                                "{} Đã có kịch bản",
                                                egui_phosphor::regular::CHECK_CIRCLE
                                            ),
                                            theme::ACCENT_EMERALD,
                                        );
                                    }
                                },
                                |ui| {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new("Kịch bản thuyết minh (Narration Script)")
                                                .size(12.0)
                                                .strong()
                                                .color(theme::TEXT_SECONDARY),
                                        )
                                        .truncate(),
                                    );
                                },
                            );
                            ui.add_space(4.0);
                            if ui
                                .add(
                                    egui::TextEdit::multiline(&mut state.edit_script)
                                        .desired_rows(6)
                                        .desired_width(field_w)
                                        .hint_text(
                                            "Sẽ được Gemini tự động sinh khi chạy tập này (hoặc bạn có thể nhập sẵn).",
                                        ),
                                )
                                .with_text_cursor()
                                .changed()
                            {
                                state.edit_dirty = true;
                            }
                            ui.add_space(10.0);
                        });
                });
            },
        );
    });

    // TikTok Direct Post / Inbox UX Audit Modal
    render_tiktok_publish_modal(ui.ctx(), &mut state.tiktok_modal, &mut actions);
    // Confirm before overwriting an already-rendered format video
    render_regenerate_confirm_modal(ui.ctx(), &mut state.regenerate_confirm, &mut actions);

    actions
}

fn render_regenerate_confirm_modal(
    ctx: &egui::Context,
    modal_slot: &mut Option<RegenerateConfirmModal>,
    actions: &mut Vec<PlannerAction>,
) {
    let Some(modal) = modal_slot.clone() else {
        return;
    };

    let mut close_modal = false;
    let fmt_label = modal.video_format.label();

    egui::Window::new(format!(
        "{} Xác nhận tạo lại video",
        egui_phosphor::regular::WARNING_CIRCLE
    ))
    .collapsible(false)
    .resizable(false)
    .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
    .default_width(430.0)
    .max_width(430.0)
    .frame(
        egui::Frame::window(&ctx.style())
            .fill(theme::BG_CARD)
            .stroke(Stroke::new(1.0_f32, theme::ACCENT_AMBER.gamma_multiply(0.55)))
            .corner_radius(CornerRadius::same(10))
            .inner_margin(Margin::same(16)),
    )
    .show(ctx, |ui| {
        ui.add(
            egui::Label::new(
                RichText::new(format!(
                    "Video định dạng {} của Tập #{:02} ({}) đã tồn tại.",
                    fmt_label, modal.episode_index, modal.episode_title
                ))
                .size(13.0)
                .strong()
                .color(theme::TEXT_PRIMARY),
            )
            .wrap(),
        );
        ui.add_space(6.0);
        ui.add(
            egui::Label::new(
                RichText::new(
                    "Bạn có muốn tạo lại và ghi đè file của định dạng này không? Video của định dạng còn lại (16:9 hoặc 9:16 nếu đã tạo) vẫn sẽ được giữ nguyên để upload cả 2 nền tảng.",
                )
                .size(12.0)
                .color(theme::TEXT_SECONDARY),
            )
            .wrap(),
        );
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            if ui
                .add(theme::primary_button(format!(
                    "{} Tạo lại {}",
                    egui_phosphor::regular::ARROWS_CLOCKWISE,
                    modal.video_format.short_label()
                )))
                .with_action_cursor()
                .clicked()
            {
                actions.push(PlannerAction::GenerateEpisodeVideo {
                    plan_id: modal.plan_id.clone(),
                    episode_id: modal.episode_id.clone(),
                    dry_run: modal.dry_run,
                    force_regenerate: true,
                });
                close_modal = true;
            }
            ui.add_space(6.0);
            if ui
                .add(theme::secondary_button(format!(
                    "{} Hủy",
                    egui_phosphor::regular::X
                )))
                .with_action_cursor()
                .clicked()
            {
                close_modal = true;
            }
        });
    });

    if close_modal {
        *modal_slot = None;
    }
}

fn privacy_level_label(code: &str) -> String {
    match code {
        "PUBLIC_TO_EVERYONE" => "Công khai (PUBLIC_TO_EVERYONE)".to_string(),
        "MUTUAL_FOLLOW_FRIENDS" => "Bạn bè (MUTUAL_FOLLOW_FRIENDS)".to_string(),
        "FOLLOWER_OF_CREATOR" => "Người theo dõi (FOLLOWER_OF_CREATOR)".to_string(),
        "SELF_ONLY" => "Chỉ mình tôi (SELF_ONLY)".to_string(),
        other => other.to_string(),
    }
}

fn render_tiktok_publish_modal(
    ctx: &egui::Context,
    modal: &mut TikTokPublishModalState,
    actions: &mut Vec<PlannerAction>,
) {
    if !modal.open {
        return;
    }

    let mut keep_open = modal.open;
    egui::Window::new(format!(
        "{} Đăng lên TikTok — Tập #{:02}",
        egui_phosphor::fill::TIKTOK_LOGO,
        modal.episode_index
    ))
    .open(&mut keep_open)
    .collapsible(false)
    .resizable(true)
    .default_width(540.0)
    .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
    .show(ctx, |ui| {
        // 1. Connected TikTok Creator identity (required by TikTok Direct Post UX Guidelines)
        theme::card_frame().show(ui, |ui| {
            let mut refresh_clicked = false;
            centered_split_row(
                ui,
                26.0,
                |ui| {
                    if ui
                        .add_enabled(
                            !modal.loading_creator_info && !modal.publishing,
                            theme::secondary_button(format!(
                                "{} Làm mới",
                                egui_phosphor::regular::ARROWS_CLOCKWISE
                            )),
                        )
                        .with_action_cursor()
                        .clicked()
                    {
                        refresh_clicked = true;
                    }
                },
                |ui| {
                    if modal.loading_creator_info {
                        ui.add(egui::Spinner::new().size(14.0).color(theme::ACCENT_SKY));
                        ui.label(
                            RichText::new("Đang tải creator_info từ TikTok...")
                                .size(12.0)
                                .color(theme::TEXT_SECONDARY),
                        );
                    } else if let Some(ref info) = modal.creator_info {
                        ui.label(
                            RichText::new(format!(
                                "{} {} (@{})  •  Tối đa {}s",
                                egui_phosphor::fill::USER_CIRCLE,
                                info.creator_nickname,
                                if info.creator_username.is_empty() {
                                    "connected"
                                } else {
                                    &info.creator_username
                                },
                                info.max_video_post_duration_sec
                            ))
                            .strong()
                            .color(theme::ACCENT_EMERALD),
                        );
                    } else {
                        ui.label(
                            RichText::new(
                                "Chưa có creator_info — kiểm tra kết nối TikTok trong Settings.",
                            )
                            .size(12.0)
                            .color(theme::ACCENT_AMBER),
                        );
                    }
                },
            );
            if refresh_clicked {
                modal.loading_creator_info = true;
                modal.status_message = None;
                actions.push(PlannerAction::QueryTikTokCreatorInfo);
            }
        });

        ui.add_space(8.0);

        // 2. Select local MP4 file (9:16 preferred if available)
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new("File video:")
                    .strong()
                    .color(theme::TEXT_SECONDARY),
            );
            if let Some(ref p9) = modal.available_9x16 {
                let selected = modal.selected_video_path == *p9;
                if ui
                    .selectable_label(selected, "9:16 Dọc (TikTok/Shorts)")
                    .with_action_cursor()
                    .clicked()
                {
                    modal.selected_video_path = p9.clone();
                }
            }
            if let Some(ref p16) = modal.available_16x9 {
                let selected = modal.selected_video_path == *p16;
                if ui
                    .selectable_label(selected, "16:9 Ngang")
                    .with_action_cursor()
                    .clicked()
                {
                    modal.selected_video_path = p16.clone();
                }
            }
        });
        ui.label(
            RichText::new(&modal.selected_video_path)
                .monospace()
                .size(11.0)
                .color(theme::TEXT_MUTED),
        );

        ui.add_space(8.0);

        // 3. Publish Mode (Direct Post vs Inbox Draft)
        ui.label(
            RichText::new("Chế độ đăng")
                .strong()
                .color(theme::TEXT_SECONDARY),
        );
        ui.horizontal_wrapped(|ui| {
            if ui
                .radio_value(
                    &mut modal.mode,
                    TikTokPublishMode::DirectPost,
                    TikTokPublishMode::DirectPost.label(),
                )
                .with_action_cursor()
                .clicked()
            {}
            if ui
                .radio_value(
                    &mut modal.mode,
                    TikTokPublishMode::InboxDraft,
                    TikTokPublishMode::InboxDraft.label(),
                )
                .with_action_cursor()
                .clicked()
            {}
        });

        ui.add_space(8.0);

        // 4. Caption
        ui.label(
            RichText::new("Caption / Mô tả bài đăng")
                .strong()
                .color(theme::TEXT_SECONDARY),
        );
        ui.add(
            egui::TextEdit::multiline(&mut modal.caption)
                .desired_rows(3)
                .desired_width(f32::INFINITY)
                .hint_text("Nhập caption & hashtag cho video TikTok..."),
        )
        .with_text_cursor();

        if modal.mode == TikTokPublishMode::DirectPost {
            ui.add_space(10.0);

            // 5. Privacy Level (NO pre-selected default per TikTok UX Guidelines)
            ui.label(
                RichText::new("Privacy Level (Bắt buộc chọn thủ công)")
                    .strong()
                    .color(theme::TEXT_SECONDARY),
            );
            let privacy_options: Vec<String> = modal
                .creator_info
                .as_ref()
                .map(|c| c.privacy_level_options.clone())
                .filter(|v| !v.is_empty())
                .unwrap_or_else(|| {
                    vec![
                        "SELF_ONLY".to_string(),
                        "MUTUAL_FOLLOW_FRIENDS".to_string(),
                        "FOLLOWER_OF_CREATOR".to_string(),
                        "PUBLIC_TO_EVERYONE".to_string(),
                    ]
                });
            let selected_label = modal
                .privacy_level
                .as_deref()
                .map(privacy_level_label)
                .unwrap_or_else(|| "-- Chọn mức hiển thị --".to_string());

            egui::ComboBox::from_id_salt("tiktok_privacy_level_combo")
                .width(320.0)
                .selected_text(selected_label)
                .show_ui(ui, |ui| {
                    for opt in &privacy_options {
                        let is_sel = modal.privacy_level.as_deref() == Some(opt.as_str());
                        if ui
                            .selectable_label(is_sel, privacy_level_label(opt))
                            .with_action_cursor()
                            .clicked()
                        {
                            modal.privacy_level = Some(opt.clone());
                        }
                    }
                })
                .response
                .with_action_cursor();

            ui.add_space(8.0);

            // 6. Interaction toggles (unchecked by default, disabled if creator_info disables)
            let comment_disabled = modal
                .creator_info
                .as_ref()
                .map(|c| c.comment_disabled)
                .unwrap_or(false);
            let duet_disabled = modal
                .creator_info
                .as_ref()
                .map(|c| c.duet_disabled)
                .unwrap_or(false);
            let stitch_disabled = modal
                .creator_info
                .as_ref()
                .map(|c| c.stitch_disabled)
                .unwrap_or(false);

            ui.label(
                RichText::new("Tương tác người xem (mặc định tắt)")
                    .strong()
                    .color(theme::TEXT_SECONDARY),
            );
            ui.horizontal_wrapped(|ui| {
                ui.add_enabled(
                    !comment_disabled,
                    egui::Checkbox::new(&mut modal.allow_comment, "Allow Comment"),
                )
                .with_action_cursor();
                ui.add_enabled(
                    !duet_disabled,
                    egui::Checkbox::new(&mut modal.allow_duet, "Allow Duet"),
                )
                .with_action_cursor();
                ui.add_enabled(
                    !stitch_disabled,
                    egui::Checkbox::new(&mut modal.allow_stitch, "Allow Stitch"),
                )
                .with_action_cursor();
            });

            ui.add_space(8.0);

            // 7. Mandatory TikTok Music Usage Confirmation
            ui.checkbox(
                &mut modal.music_usage_confirmed,
                "By posting, you agree to TikTok's Music Usage Confirmation.",
            )
            .with_action_cursor();
        }

        if let Some((is_err, ref msg)) = modal.status_message {
            ui.add_space(8.0);
            let color = if is_err {
                theme::ACCENT_YOUTUBE
            } else {
                theme::ACCENT_EMERALD
            };
            ui.add(
                egui::Label::new(RichText::new(msg).size(12.0).color(color))
                    .wrap()
                    .selectable(true),
            );
        }

        ui.add_space(12.0);
        ui.separator();
        ui.add_space(8.0);

        let can_publish = !modal.publishing
            && !modal.selected_video_path.trim().is_empty()
            && match modal.mode {
                TikTokPublishMode::DirectPost => {
                    modal.privacy_level.is_some() && modal.music_usage_confirmed
                }
                TikTokPublishMode::InboxDraft => true,
            };

        ui.horizontal(|ui| {
            if ui
                .add_enabled(
                    can_publish,
                    theme::primary_button(format!(
                        "{} Publish to TikTok",
                        egui_phosphor::regular::PAPER_PLANE_TILT
                    )),
                )
                .with_action_cursor()
                .clicked()
            {
                modal.publishing = true;
                modal.status_message = Some((false, "Đang tải video lên TikTok...".to_string()));
                actions.push(PlannerAction::PublishEpisodeToTikTok(
                    TikTokPublishRequest {
                        plan_id: modal.plan_id.clone(),
                        episode_id: modal.episode_id.clone(),
                        video_path: modal.selected_video_path.clone(),
                        caption: modal.caption.clone(),
                        privacy_level: modal.privacy_level.clone(),
                        allow_comment: modal.allow_comment,
                        allow_duet: modal.allow_duet,
                        allow_stitch: modal.allow_stitch,
                        mode: modal.mode,
                        music_usage_confirmed: modal.music_usage_confirmed,
                    },
                ));
            }
            if modal.publishing {
                ui.add(egui::Spinner::new().size(16.0).color(theme::ACCENT_SKY));
            }
        });
    });

    modal.open = keep_open;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn centered_split_row_aligns_left_and_right_without_clipping() {
        let ctx = egui::Context::default();
        theme::apply_theme(&ctx);

        let mut left_rect = egui::Rect::NOTHING;
        let mut right_rect = egui::Rect::NOTHING;
        let mut container_rect = egui::Rect::NOTHING;
        let mut query = String::new();

        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.allocate_ui_with_layout(
                    egui::vec2(300.0, 200.0),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        theme::card_frame().show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            container_rect = ui.available_rect_before_wrap();
                            let header_w = ui.available_width().max(0.0);
                            let search_outer_w = (header_w - 165.0)
                                .clamp(110.0, 180.0)
                                .min((header_w - 110.0).max(96.0));
                            centered_split_row(
                                ui,
                                datetime_picker::CONTROL_HEIGHT,
                                |ui| {
                                    right_rect = ui
                                        .add(
                                            egui::TextEdit::singleline(&mut query)
                                                .hint_text("Lọc tập...")
                                                .desired_width((search_outer_w - 12.0).max(80.0))
                                                .margin(Margin::symmetric(6, 4))
                                                .vertical_align(egui::Align::Center),
                                        )
                                        .rect;
                                },
                                |ui| {
                                    left_rect = ui
                                        .add(
                                            egui::Label::new(
                                                RichText::new("Danh sách tập (30)")
                                                    .size(14.5)
                                                    .strong()
                                                    .color(theme::TEXT_PRIMARY),
                                            )
                                            .truncate(),
                                        )
                                        .rect;
                                },
                            );
                        });
                    },
                );
            });
        });

        assert!(
            (left_rect.center().y - right_rect.center().y).abs() <= 1.0,
            "Header vertical center mismatch: left={} vs right={}",
            left_rect.center().y,
            right_rect.center().y
        );
        assert!(
            right_rect.max.x <= container_rect.max.x + 1.0,
            "Search box clipped right edge: right.max.x={} > container.max.x={}",
            right_rect.max.x,
            container_rect.max.x
        );
        assert!(
            left_rect.max.x <= right_rect.min.x,
            "Header label overlapped search box: left.max.x={} > right.min.x={}",
            left_rect.max.x,
            right_rect.min.x
        );
    }

    #[test]
    fn episode_card_metadata_row_aligns_labels_and_status_pill() {
        let ctx = egui::Context::default();
        theme::apply_theme(&ctx);

        let mut label_rect = egui::Rect::NOTHING;
        let mut pill_rect = egui::Rect::NOTHING;

        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.allocate_ui_with_layout(
                    egui::vec2(320.0, 120.0),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        centered_split_row(
                            ui,
                            22.0,
                            |ui| {
                                let before = ui.cursor();
                                theme::status_pill(ui, "Đã tạo video", theme::ACCENT_SKY);
                                pill_rect = ui.min_rect().intersect(egui::Rect::from_min_max(
                                    egui::pos2(ui.min_rect().min.x, before.min.y),
                                    ui.min_rect().max,
                                ));
                            },
                            |ui| {
                                label_rect = ui
                                    .label(
                                        RichText::new("#01")
                                            .monospace()
                                            .strong()
                                            .color(theme::ACCENT_INDIGO),
                                    )
                                    .rect;
                            },
                        );
                    },
                );
            });
        });

        assert!(
            (label_rect.center().y - pill_rect.center().y).abs() <= 1.5,
            "Metadata row vertical center mismatch: label={} vs pill={}",
            label_rect.center().y,
            pill_rect.center().y
        );
    }

    #[test]
    fn inspector_time_row_stays_compact_and_aligned_in_tall_panel() {
        let ctx = egui::Context::default();
        theme::apply_theme(&ctx);

        let mut date_str = "2026-12-11".to_string();
        let mut time_str = "19:00".to_string();
        let mut date_label_rect = egui::Rect::NOTHING;
        let mut time_label_rect = egui::Rect::NOTHING;
        let mut date_control_rect = egui::Rect::NOTHING;
        let mut time_row_rect = egui::Rect::NOTHING;

        let raw_input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(800.0, 800.0),
            )),
            ..Default::default()
        };

        let _ = ctx.run(raw_input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.allocate_ui_with_layout(
                    egui::vec2(640.0, 800.0),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.horizontal_top(|ui| {
                            ui.vertical(|ui| {
                                date_label_rect = ui
                                    .label(
                                        RichText::new("Ngày đăng")
                                            .size(12.0)
                                            .color(theme::TEXT_SECONDARY),
                                    )
                                    .rect;
                                let before_y = ui.cursor().min.y;
                                datetime_picker::date_picker(
                                    ui,
                                    "test_inspector_date",
                                    &mut date_str,
                                    true,
                                );
                                date_control_rect = egui::Rect::from_min_max(
                                    egui::pos2(ui.min_rect().min.x, before_y),
                                    ui.min_rect().max,
                                );
                            });
                            ui.add_space(10.0);
                            ui.vertical(|ui| {
                                time_label_rect = ui
                                    .label(
                                        RichText::new(format!(
                                            "{} Giờ đăng",
                                            egui_phosphor::regular::CLOCK
                                        ))
                                        .size(12.0)
                                        .color(theme::TEXT_SECONDARY),
                                    )
                                    .rect;
                                time_row_rect = centered_control_row(
                                    ui,
                                    datetime_picker::CONTROL_HEIGHT,
                                    true,
                                    |ui| {
                                        datetime_picker::time_picker(
                                            ui,
                                            "test_inspector_time",
                                            &mut time_str,
                                            true,
                                        );
                                        render_time_preset_chips(ui, &mut time_str, true);
                                    },
                                )
                                .response
                                .rect;
                            });
                        });
                    },
                );
            });
        });

        assert!(
            time_row_rect.height() <= 64.0,
            "Giờ đăng row expanded vertically inside 800px panel: height={} (rect={:?})",
            time_row_rect.height(),
            time_row_rect
        );
        let gap_below_label = time_row_rect.min.y - time_label_rect.max.y;
        assert!(
            gap_below_label <= 12.0,
            "Giờ đăng row pushed far below its label: gap={}px (label={:?}, row={:?})",
            gap_below_label,
            time_label_rect,
            time_row_rect
        );
        assert!(
            (date_control_rect.min.y - time_row_rect.min.y).abs() <= 2.0,
            "Ngày đăng and Giờ đăng controls misaligned vertically: date.min.y={} vs time.min.y={} (date_label={:?}, time_label={:?})",
            date_control_rect.min.y,
            time_row_rect.min.y,
            date_label_rect,
            time_label_rect
        );
    }
}
