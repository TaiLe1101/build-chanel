use std::collections::HashSet;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use chrono::Local;
use eframe::egui::{self, Color32, CornerRadius, Margin, RichText, Stroke};

use crate::logger::LogBuffer;
use crate::models::{
    normalize_hh_mm, AiSkill, AppSettings, AutomationState, EngineCommand, EngineEvent,
    GeminiBackend, GeminiModelCache, LogEntry, LogLevel, PausedSession, PendingAction,
    PipelineProgress, SeriesPlan, YouTubePlaylistInfo,
};
use crate::services::engine::{spawn_engine, EngineHandle};
use crate::storage::{self, Storage};
use crate::ui::dashboard::{self, DashboardAction, DashboardState};
use crate::ui::log_panel::{self, LogPanelState};
use crate::ui::planner::{self, PlannerAction, PlannerState};
use crate::ui::settings::{self, SettingsAction, SettingsState};
use crate::ui::skills::{self, SkillsAction, SkillsState};
use crate::ui::theme::{self, ResponseCursorExt};
use crate::ui::tray::{self, SystemTray};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavTab {
    Dashboard,
    Planner,
    Skills,
    Settings,
}

#[derive(Debug, Clone)]
pub struct ToastNotification {
    pub is_error: bool,
    pub message: String,
}

pub struct AutoYouTubeApp {
    pub storage: Storage,
    pub settings: AppSettings,
    pub gemini_models: GeminiModelCache,
    pub plans: Vec<SeriesPlan>,
    pub skills: Vec<AiSkill>,
    pub progress: PipelineProgress,
    pub log_buffer: LogBuffer,
    pub engine: EngineHandle,
    pub window_hidden: Arc<AtomicBool>,
    pub force_exit: Arc<AtomicBool>,
    pub main_hwnd: Arc<AtomicIsize>,
    pub tray: Option<SystemTray>,

    pub active_tab: NavTab,
    pub show_log_panel: bool,
    pub notification: Option<ToastNotification>,

    pub dashboard_state: DashboardState,
    pub planner_state: PlannerState,
    pub skills_state: SkillsState,
    pub settings_state: SettingsState,
    pub log_panel_state: LogPanelState,
    pub pending_actions: HashSet<PendingAction>,
    pub paused_session: Option<PausedSession>,
    pub youtube_playlists: Vec<YouTubePlaylistInfo>,
}

impl AutoYouTubeApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::configure_fonts(&cc.egui_ctx);
        theme::apply_theme(&cc.egui_ctx);

        let storage = Storage::default();
        let settings = storage.load_settings().unwrap_or_default();
        let gemini_models = storage.load_gemini_models();
        let plans = storage.load_plans().unwrap_or_default();
        let skills = storage.load_skills();
        let paused_session = storage.load_paused_session();

        let window_hidden = Arc::new(AtomicBool::new(false));
        let force_exit = Arc::new(AtomicBool::new(false));
        let main_hwnd = Arc::new(AtomicIsize::new(tray::resolve_main_hwnd()));

        let engine = spawn_engine(
            settings.clone(),
            plans.clone(),
            storage.clone(),
            cc.egui_ctx.clone(),
            Arc::clone(&window_hidden),
        );

        let log_buffer = LogBuffer::default();
        let tray = match SystemTray::init(
            cc.egui_ctx.clone(),
            engine.cmd_tx.clone(),
            Arc::clone(&window_hidden),
            Arc::clone(&force_exit),
            Arc::clone(&main_hwnd),
        ) {
            Ok(tray) => Some(tray),
            Err(err) => {
                log_buffer.push(LogEntry::new(
                    LogLevel::Warning,
                    "Hệ thống",
                    format!("Không thể khởi tạo System Tray: {err}"),
                ));
                None
            }
        };
        log_buffer.push(LogEntry::new(
            LogLevel::Info,
            "Hệ thống",
            format!(
                "Auto YouTube Studio đã sẵn sàng. Đã tải {} kế hoạch series.",
                plans.len()
            ),
        ));
        if !gemini_models.models.is_empty() {
            log_buffer.push(LogEntry::new(
                LogLevel::Info,
                "Gemini",
                format!(
                    "Đã nạp {} model Gemini từ SQLite (data/auto_youtube.db).",
                    gemini_models.models.len()
                ),
            ));
        }
        let cred_path = settings.youtube_credentials_path.trim();
        if !cred_path.is_empty()
            && Path::new(cred_path).exists()
            && !settings.youtube_client_id.trim().is_empty()
            && !settings.youtube_client_secret.trim().is_empty()
        {
            log_buffer.push(LogEntry::new(
                LogLevel::Info,
                "YouTube/OAuth",
                format!("Đã sẵn sàng thông tin YouTube OAuth2 từ '{}'.", cred_path),
            ));
        }

        if !skills.is_empty() {
            let enabled_skills = skills.iter().filter(|s| s.enabled).count();
            log_buffer.push(LogEntry::new(
                LogLevel::Info,
                "Skills",
                format!(
                    "Đã tải {} AI Skills ({} đang bật) từ SQLite (data/auto_youtube.db).",
                    skills.len(),
                    enabled_skills
                ),
            ));
        }

        let planner_state = PlannerState::new(settings.dry_run, &plans);
        let skills_state = SkillsState::new(&skills);
        let settings_state = SettingsState::from_settings(&settings, &gemini_models);

        Self {
            storage,
            settings,
            gemini_models,
            plans,
            skills,
            progress: PipelineProgress::default(),
            log_buffer,
            engine,
            window_hidden,
            force_exit,
            main_hwnd,
            tray,
            active_tab: NavTab::Dashboard,
            show_log_panel: false,
            notification: None,
            dashboard_state: DashboardState::default(),
            planner_state,
            skills_state,
            settings_state,
            log_panel_state: LogPanelState::default(),
            pending_actions: HashSet::new(),
            paused_session,
            youtube_playlists: Vec::new(),
        }
    }

    fn send_command(&mut self, cmd: EngineCommand) {
        let pending_tag = match &cmd {
            EngineCommand::TestGeminiConnection => Some(PendingAction::TestGemini),
            EngineCommand::TestCitVoiceConnection { .. } => Some(PendingAction::TestCitVoice),
            EngineCommand::StartCitSidecar { .. } | EngineCommand::StopCitSidecar => {
                Some(PendingAction::ToggleCitSidecar)
            }
            EngineCommand::TestRedisConnection { .. } => Some(PendingAction::TestRedis),
            EngineCommand::StartYoutubeOAuth => Some(PendingAction::YoutubeOAuth),
            EngineCommand::FetchYouTubePlaylists => Some(PendingAction::FetchYouTubePlaylists),
            EngineCommand::StartTikTokOAuth => Some(PendingAction::TikTokOAuth),
            EngineCommand::ImportSkillFromUrl { .. } => Some(PendingAction::ImportSkill),
            EngineCommand::GeneratePlan(_) => Some(PendingAction::GeneratePlan),
            EngineCommand::StartAutomation { .. } => Some(PendingAction::StartAutomation),
            EngineCommand::ResumePaused => Some(PendingAction::ResumePaused),
            EngineCommand::GenerateEpisodeVideo { episode_id, .. } => {
                Some(PendingAction::GenerateEpisodeVideo(episode_id.clone()))
            }
            EngineCommand::RunSingleEpisode { episode_id, .. } => {
                Some(PendingAction::RunSingleEpisode(episode_id.clone()))
            }
            EngineCommand::RegenerateEpisodeOutline { episode_id, .. } => {
                Some(PendingAction::RegenerateOutline(episode_id.clone()))
            }
            EngineCommand::RegenerateEpisodeNarration { episode_id, .. } => {
                Some(PendingAction::RegenerateNarration(episode_id.clone()))
            }
            _ => None,
        };
        if let Some(ref tag) = pending_tag {
            self.pending_actions.insert(tag.clone());
        }
        if let Err(err) = self.engine.cmd_tx.send(cmd) {
            if let Some(ref tag) = pending_tag {
                self.pending_actions.remove(tag);
            }
            self.notification = Some(ToastNotification {
                is_error: true,
                message: format!("Không thể gửi lệnh tới automation engine: {err}"),
            });
        }
    }

    fn upsert_local_plan(&mut self, plan: SeriesPlan) {
        if let Some(existing) = self.plans.iter_mut().find(|p| p.id == plan.id) {
            *existing = plan;
        } else {
            self.plans.push(plan);
        }
        self.planner_state.invalidate_inspector_cache();
    }

    fn poll_engine_events(&mut self) {
        while let Ok(event) = self.engine.event_rx.try_recv() {
            match event {
                EngineEvent::Log(entry) => {
                    self.log_buffer.push(entry);
                }
                EngineEvent::PlanGenerated(plan) => {
                    let plan_id = plan.id.clone();
                    self.upsert_local_plan(plan);
                    self.planner_state.select_plan(plan_id.clone());
                    self.planner_state.show_new_plan_form = false;
                    self.dashboard_state.selected_plan_id = Some(plan_id);
                }
                EngineEvent::PlanUpdated(plan) => {
                    self.upsert_local_plan(plan);
                }
                EngineEvent::ProgressUpdated(prog) => {
                    self.progress = prog;
                }
                EngineEvent::SettingsUpdated(new_settings) => {
                    self.settings = new_settings.clone();
                    self.settings_state
                        .sync_from_engine(&new_settings, &self.gemini_models);
                    self.planner_state.dry_run = new_settings.dry_run;
                }
                EngineEvent::GeminiModelsUpdated(cache) => {
                    self.gemini_models = cache;
                    self.settings_state.sync_gemini_models(&self.gemini_models);
                }
                EngineEvent::CitVoicesUpdated {
                    voices,
                    engine_summary,
                } => {
                    self.settings_state.sync_cit_voices(voices, engine_summary);
                }
                EngineEvent::CitSidecarStatusChanged(status) => {
                    self.settings_state.cit_sidecar_status = status;
                }
                EngineEvent::YouTubePlaylistsUpdated(playlists) => {
                    self.youtube_playlists = playlists;
                }
                EngineEvent::PausedSessionUpdated(session) => {
                    self.paused_session = session;
                }
                EngineEvent::ActionFinished(action) => {
                    self.pending_actions.remove(&action);
                }
                EngineEvent::SkillsUpdated(updated_skills) => {
                    self.skills = updated_skills;
                    if let Some(last) = self.skills.last() {
                        self.skills_state.select_skill(last);
                    } else {
                        self.skills_state.invalidate_editor_cache();
                    }
                }
                EngineEvent::TikTokCreatorInfoLoaded(res) => {
                    self.planner_state.tiktok_modal.on_creator_info_loaded(res);
                }
                EngineEvent::TikTokPublishFinished(res) => {
                    self.planner_state.tiktok_modal.on_publish_finished(res);
                }
                EngineEvent::Notification { is_error, message } => {
                    self.notification = Some(ToastNotification { is_error, message });
                }
            }
        }
    }

    fn render_custom_title_bar(&mut self, ctx: &egui::Context) {
        let bar_height = crate::app_settings::LAYOUT_CONFIG.title_bar_height;
        let is_maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        let tray_available = self.tray.is_some();

        egui::TopBottomPanel::top("custom_title_bar")
            .resizable(false)
            .exact_height(bar_height)
            .frame(
                egui::Frame::new()
                    .fill(theme::BG_PANEL)
                    .inner_margin(Margin::ZERO),
            )
            .show(ctx, |ui| {
                let full_rect = ui.max_rect();
                let btn_width = 40.0_f32;
                let buttons_total_width = btn_width * 4.0;
                let drag_right = (full_rect.right() - buttons_total_width).max(full_rect.left());

                let drag_top = if is_maximized {
                    full_rect.top()
                } else {
                    (full_rect.top() + 5.0).min(full_rect.bottom())
                };
                let drag_rect = egui::Rect::from_min_max(
                    egui::pos2(full_rect.left(), drag_top),
                    egui::pos2(drag_right, full_rect.bottom()),
                );

                // Draggable & double-clickable title bar region (left branding + middle empty space)
                let drag_resp = ui.interact(
                    drag_rect,
                    egui::Id::new("custom_title_bar_drag"),
                    egui::Sense::click_and_drag(),
                );
                if drag_resp.double_clicked() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!is_maximized));
                } else if drag_resp.drag_started_by(egui::PointerButton::Primary) {
                    ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                }

                // Left: Compact YouTube logo + app title + subtle version badge
                let brand_rect = drag_rect.shrink2(egui::vec2(12.0, 0.0));
                if brand_rect.width() > 20.0 {
                    ui.scope_builder(
                        egui::UiBuilder::new()
                            .max_rect(brand_rect)
                            .layout(egui::Layout::left_to_right(egui::Align::Center)),
                        |ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            ui.label(
                                RichText::new(egui_phosphor::fill::YOUTUBE_LOGO)
                                    .size(16.0)
                                    .color(theme::ACCENT_YOUTUBE),
                            );
                            ui.add(
                                egui::Label::new(
                                    RichText::new("Auto YouTube Studio")
                                        .size(13.0)
                                        .strong()
                                        .color(theme::TEXT_PRIMARY),
                                )
                                .truncate(),
                            );
                            if brand_rect.width() > 280.0 {
                                ui.label(
                                    RichText::new(format!("v{}", env!("CARGO_PKG_VERSION")))
                                        .size(10.5)
                                        .color(theme::TEXT_MUTED),
                                );
                            }
                        },
                    );
                }

                // Right: 4 custom window action buttons in exact order:
                // [1] Minimize to Tray | [2] Minimize to Taskbar | [3] Maximize/Restore | [4] Close (X)
                let btn_rect = |index: usize| {
                    let left = drag_right + btn_width * (index as f32);
                    egui::Rect::from_min_max(
                        egui::pos2(left, full_rect.top()),
                        egui::pos2(left + btn_width, full_rect.bottom()),
                    )
                };

                // 1. Thu xuống Tray
                if title_bar_button(
                    ui,
                    "titlebar_btn_tray",
                    btn_rect(0),
                    egui_phosphor::regular::ARROW_LINE_DOWN,
                    "Thu xuống System Tray (chạy nền 0% CPU/GPU)",
                    tray_available,
                    false,
                )
                .clicked()
                {
                    tray::hide_window_to_tray(ctx, &self.window_hidden, &self.main_hwnd);
                    self.log_buffer.push(LogEntry::new(
                        LogLevel::Info,
                        "Hệ thống",
                        "Đã thu gọn ứng dụng xuống System Tray (0% CPU/GPU UI). Nhấp vào biểu tượng khay hệ thống để mở lại.",
                    ));
                }

                // 2. Thu xuống Taskbar
                if title_bar_button(
                    ui,
                    "titlebar_btn_minimize",
                    btn_rect(1),
                    egui_phosphor::regular::MINUS,
                    "Thu xuống Taskbar",
                    true,
                    false,
                )
                .clicked()
                {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                }

                // 3. Phóng to / Khôi phục
                let (max_icon, max_tooltip) = if is_maximized {
                    (egui_phosphor::regular::COPY, "Khôi phục kích thước")
                } else {
                    (egui_phosphor::regular::SQUARE, "Phóng to")
                };
                if title_bar_button(
                    ui,
                    "titlebar_btn_maximize",
                    btn_rect(2),
                    max_icon,
                    max_tooltip,
                    true,
                    false,
                )
                .clicked()
                {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!is_maximized));
                }

                // 4. Đóng (X)
                if title_bar_button(
                    ui,
                    "titlebar_btn_close",
                    btn_rect(3),
                    egui_phosphor::regular::X,
                    "Đóng ứng dụng",
                    true,
                    true,
                )
                .clicked()
                {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }

                // Crisp 1px bottom divider stroke across the entire title bar
                ui.painter().hline(
                    full_rect.x_range(),
                    full_rect.bottom() - 0.5,
                    Stroke::new(1.0_f32, theme::BORDER),
                );
            });
    }

    fn render_sidebar(&mut self, ctx: &egui::Context) {
        egui::SidePanel::left("nav_sidebar")
            .resizable(false)
            .exact_width(crate::app_settings::LAYOUT_CONFIG.sidebar_width)
            .frame(
                egui::Frame::new()
                    .fill(theme::BG_PANEL)
                    .stroke(Stroke::new(1.0_f32, theme::BORDER))
                    .inner_margin(Margin::same(14)),
            )
            .show(ctx, |ui| {
                // App Branding Header
                ui.horizontal(|ui| {
                    egui::Frame::new()
                        .fill(theme::ACCENT_YOUTUBE.gamma_multiply(0.18))
                        .stroke(Stroke::new(
                            1.0_f32,
                            theme::ACCENT_YOUTUBE.gamma_multiply(0.5),
                        ))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::same(6))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(egui_phosphor::fill::YOUTUBE_LOGO)
                                    .size(22.0)
                                    .color(theme::ACCENT_YOUTUBE),
                            );
                        });
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new("Auto YouTube")
                                .size(16.0)
                                .strong()
                                .color(theme::TEXT_PRIMARY),
                        );
                        ui.label(
                            RichText::new("AI Channel Studio")
                                .size(11.0)
                                .color(theme::TEXT_MUTED),
                        );
                    });
                });

                ui.add_space(16.0);
                ui.separator();
                ui.add_space(12.0);

                ui.label(
                    RichText::new("ĐIỀU HƯỚNG")
                        .size(10.5)
                        .strong()
                        .color(theme::TEXT_MUTED),
                );
                ui.add_space(6.0);

                self.nav_item(
                    ui,
                    NavTab::Dashboard,
                    egui_phosphor::regular::CHART_PIE_SLICE,
                    "Dashboard",
                    "Tổng quan & Báo cáo",
                );
                ui.add_space(4.0);
                self.nav_item(
                    ui,
                    NavTab::Planner,
                    egui_phosphor::regular::ROCKET_LAUNCH,
                    "Kế hoạch & Tự động",
                    "Tạo series & Chạy tự động",
                );
                ui.add_space(4.0);
                self.nav_item(
                    ui,
                    NavTab::Skills,
                    egui_phosphor::regular::SPARKLE,
                    "AI Skills",
                    "Kỹ năng & Prompt ngoài",
                );
                ui.add_space(4.0);
                self.nav_item(
                    ui,
                    NavTab::Settings,
                    egui_phosphor::regular::GEAR,
                    "Cài đặt",
                    "API Keys & Hệ thống",
                );

                // Bottom Status Section
                ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                    // Toggle Live Log Panel button
                    let log_btn_text = if self.show_log_panel {
                        format!("{} Thu gọn Nhật ký", egui_phosphor::regular::SIDEBAR_SIMPLE)
                    } else {
                        format!(
                            "{} Mở Nhật ký (Log)",
                            egui_phosphor::regular::SIDEBAR_SIMPLE
                        )
                    };
                    if ui
                        .add_sized(
                            [ui.available_width(), 32.0],
                            theme::secondary_button(log_btn_text),
                        )
                        .with_action_cursor()
                        .clicked()
                    {
                        self.show_log_panel = !self.show_log_panel;
                    }

                    ui.add_space(10.0);

                    // API Status Dots + Automation Status Card
                    egui::Frame::new()
                        .fill(theme::BG_CARD)
                        .stroke(Stroke::new(1.0_f32, theme::BORDER))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::same(10))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());

                            // Automation state badge
                            let state_color = theme::automation_state_color(&self.progress.state);
                            ui.horizontal(|ui| {
                                if self.progress.state.is_busy() {
                                    ui.add(egui::Spinner::new().size(12.0).color(state_color));
                                } else {
                                    ui.label(
                                        RichText::new(egui_phosphor::fill::CIRCLE)
                                            .size(9.0)
                                            .color(state_color),
                                    );
                                }
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(theme::automation_state_vi(
                                            &self.progress.state,
                                        ))
                                        .size(12.0)
                                        .strong()
                                        .color(state_color),
                                    )
                                    .truncate(),
                                );
                            });

                            ui.add_space(8.0);
                            ui.separator();
                            ui.add_space(6.0);

                            // Gemini AI status dot
                            let gemini_ok = self.settings.has_gemini_configured();
                            let gemini_status = match self.settings.gemini_backend {
                                GeminiBackend::Cli => {
                                    if gemini_ok {
                                        "agy CLI"
                                    } else {
                                        "Thiếu CLI"
                                    }
                                }
                                GeminiBackend::ApiKey => {
                                    if gemini_ok {
                                        "OK"
                                    } else {
                                        "Thiếu Key"
                                    }
                                }
                            };
                            status_dot_row(
                                ui,
                                "Gemini AI",
                                gemini_status,
                                if gemini_ok {
                                    theme::ACCENT_EMERALD
                                } else {
                                    theme::ACCENT_AMBER
                                },
                            );

                            ui.add_space(4.0);

                            // YouTube OAuth status dot
                            let yt_ok = self.settings.has_youtube_oauth();
                            status_dot_row(
                                ui,
                                "YouTube OAuth",
                                if yt_ok {
                                    "Đã kết nối"
                                } else {
                                    "Chưa kết nối"
                                },
                                if yt_ok {
                                    theme::ACCENT_EMERALD
                                } else {
                                    theme::ACCENT_AMBER
                                },
                            );
                        });
                });
            });
    }

    fn nav_item(
        &mut self,
        ui: &mut egui::Ui,
        tab: NavTab,
        icon: &str,
        title: &str,
        subtitle: &str,
    ) {
        let active = self.active_tab == tab;
        let bg = if active {
            theme::ACCENT_INDIGO.gamma_multiply(0.22)
        } else {
            Color32::TRANSPARENT
        };
        let border = if active {
            theme::ACCENT_INDIGO.gamma_multiply(0.75)
        } else {
            Color32::TRANSPARENT
        };
        let title_color = theme::TEXT_PRIMARY;
        let icon_color = if active {
            theme::ACCENT_INDIGO
        } else {
            theme::TEXT_SECONDARY
        };

        let resp = egui::Frame::new()
            .fill(bg)
            .stroke(Stroke::new(1.0_f32, border))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::symmetric(10, 8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(RichText::new(icon).size(18.0).color(icon_color));
                    ui.add_space(4.0);
                    ui.vertical(|ui| {
                        ui.add(
                            egui::Label::new(
                                RichText::new(title).size(13.5).strong().color(title_color),
                            )
                            .truncate(),
                        );
                        ui.add(
                            egui::Label::new(
                                RichText::new(subtitle).size(11.0).color(theme::TEXT_MUTED),
                            )
                            .truncate(),
                        );
                    });
                });
            })
            .response
            .interact(egui::Sense::click())
            .with_action_cursor();

        if resp.clicked() {
            self.active_tab = tab;
        }
    }

    fn render_notification_banner(&mut self, ui: &mut egui::Ui) {
        let Some(notif) = self.notification.clone() else {
            return;
        };

        let accent = if notif.is_error {
            theme::ACCENT_YOUTUBE
        } else {
            theme::ACCENT_EMERALD
        };
        let icon = if notif.is_error {
            egui_phosphor::fill::WARNING_CIRCLE
        } else {
            egui_phosphor::fill::CHECK_CIRCLE
        };

        let mut dismiss = false;
        egui::Frame::new()
            .fill(accent.gamma_multiply(0.16))
            .stroke(Stroke::new(1.0_f32, accent.gamma_multiply(0.55)))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::symmetric(12, 8))
            .show(ui, |ui| {
                let inner_width = ui.available_width();
                ui.set_min_width(inner_width);
                ui.set_max_width(inner_width);

                ui.with_layout(egui::Layout::right_to_left(egui::Align::TOP), |ui| {
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(egui_phosphor::regular::X)
                                    .size(13.0)
                                    .color(theme::TEXT_SECONDARY),
                            )
                            .fill(Color32::TRANSPARENT)
                            .stroke(Stroke::NONE)
                            .min_size(egui::vec2(22.0, 22.0)),
                        )
                        .with_action_cursor()
                        .on_hover_text("Đóng thông báo")
                        .clicked()
                    {
                        dismiss = true;
                    }

                    ui.add_space(6.0);

                    let content_width = ui.available_width().max(0.0);
                    ui.allocate_ui_with_layout(
                        egui::vec2(content_width, 0.0),
                        egui::Layout::left_to_right(egui::Align::TOP),
                        |ui| {
                            ui.label(RichText::new(icon).size(16.0).color(accent));
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&notif.message)
                                        .size(13.0)
                                        .color(theme::TEXT_PRIMARY),
                                )
                                .wrap()
                                .selectable(true),
                            );
                        },
                    );
                });
            });

        if dismiss {
            self.notification = None;
        }
        ui.add_space(10.0);
    }
}

fn title_bar_button(
    ui: &mut egui::Ui,
    id_salt: &str,
    rect: egui::Rect,
    icon: &str,
    tooltip: &str,
    enabled: bool,
    is_close: bool,
) -> egui::Response {
    let resp = ui
        .add_enabled_ui(enabled, |ui| {
            ui.interact(rect, ui.make_persistent_id(id_salt), egui::Sense::click())
                .with_action_cursor()
        })
        .inner;

    let hovered = enabled && resp.hovered();
    let pressed = enabled && resp.is_pointer_button_down_on();

    let bg_fill = if !enabled {
        Color32::TRANSPARENT
    } else if is_close {
        if pressed {
            crate::app_settings::MUI_DARK.error_dark
        } else if hovered {
            theme::ACCENT_YOUTUBE
        } else {
            Color32::TRANSPARENT
        }
    } else if pressed {
        crate::app_settings::MUI_DARK.action_active
    } else if hovered {
        theme::BG_HOVER
    } else {
        Color32::TRANSPARENT
    };

    let icon_color = if !enabled {
        theme::TEXT_MUTED
    } else if hovered || pressed {
        theme::TEXT_PRIMARY
    } else {
        theme::TEXT_SECONDARY
    };

    let painter = ui.painter();
    if bg_fill != Color32::TRANSPARENT {
        painter.rect_filled(rect, CornerRadius::ZERO, bg_fill);
    }
    painter.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        icon,
        egui::FontId::proportional(14.0),
        icon_color,
    );

    resp.on_hover_text(tooltip)
}

fn handle_borderless_resize(ctx: &egui::Context) {
    let is_maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
    if is_maximized || ctx.dragged_id().is_some() {
        return;
    }

    let screen = ctx.screen_rect();
    let (hover_pos, primary_pressed) =
        ctx.input(|i| (i.pointer.hover_pos(), i.pointer.primary_pressed()));
    let Some(pos) = hover_pos else {
        return;
    };

    const BORDER: f32 = 5.0;
    let on_left = pos.x <= screen.left() + BORDER;
    let on_right = pos.x >= screen.right() - BORDER;
    let on_top = pos.y <= screen.top() + BORDER;
    let on_bottom = pos.y >= screen.bottom() - BORDER;

    let direction = match (on_left, on_right, on_top, on_bottom) {
        (true, _, true, _) => Some((
            egui::ResizeDirection::NorthWest,
            egui::CursorIcon::ResizeNwSe,
        )),
        (_, true, true, _) => Some((
            egui::ResizeDirection::NorthEast,
            egui::CursorIcon::ResizeNeSw,
        )),
        (true, _, _, true) => Some((
            egui::ResizeDirection::SouthWest,
            egui::CursorIcon::ResizeNeSw,
        )),
        (_, true, _, true) => Some((
            egui::ResizeDirection::SouthEast,
            egui::CursorIcon::ResizeNwSe,
        )),
        (true, _, _, _) => Some((
            egui::ResizeDirection::West,
            egui::CursorIcon::ResizeHorizontal,
        )),
        (_, true, _, _) => Some((
            egui::ResizeDirection::East,
            egui::CursorIcon::ResizeHorizontal,
        )),
        (_, _, true, _) => Some((
            egui::ResizeDirection::North,
            egui::CursorIcon::ResizeVertical,
        )),
        (_, _, _, true) => Some((
            egui::ResizeDirection::South,
            egui::CursorIcon::ResizeVertical,
        )),
        _ => None,
    };

    if let Some((dir, cursor)) = direction {
        ctx.set_cursor_icon(cursor);
        if primary_pressed {
            ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(dir));
        }
    }
}

fn status_dot_row(ui: &mut egui::Ui, label: &str, status: &str, color: Color32) {
    theme::horizontal_split_row(
        ui,
        |ui| {
            ui.label(RichText::new(status).size(11.0).strong().color(color));
        },
        |ui| {
            ui.label(
                RichText::new(egui_phosphor::fill::CIRCLE)
                    .size(8.0)
                    .color(color),
            );
            ui.add(
                egui::Label::new(RichText::new(label).size(11.5).color(theme::TEXT_SECONDARY))
                    .truncate(),
            );
        },
    );
}

impl eframe::App for AutoYouTubeApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_engine_events();

        if self.main_hwnd.load(Ordering::Relaxed) == 0
            && !self.window_hidden.load(Ordering::Relaxed)
        {
            let _ = tray::ensure_main_hwnd(&self.main_hwnd);
        }

        // Intercept window close button: hide to System Tray if Automation is running
        if ctx.input(|i| i.viewport().close_requested()) {
            let is_automation_running = self.progress.state == AutomationState::Running;
            if !self.force_exit.load(Ordering::SeqCst)
                && self.settings.minimize_to_tray
                && is_automation_running
                && self.tray.is_some()
            {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                tray::hide_window_to_tray(ctx, &self.window_hidden, &self.main_hwnd);
                self.log_buffer.push(LogEntry::new(
                    LogLevel::Info,
                    "Hệ thống",
                    "Ứng dụng đã thu gọn xuống System Tray (0% CPU/GPU UI) và tiếp tục chạy Automation ngầm. Nhấp vào biểu tượng khay hệ thống để mở lại.",
                ));
            }
        }

        // Keep animations (spinners & progress bars) smooth while busy,
        // ONLY when the window is visible (0% CPU/GPU when hidden in System Tray).
        if self.progress.state.is_busy() && !self.window_hidden.load(Ordering::SeqCst) {
            ctx.request_repaint_after(Duration::from_millis(100));
        }

        // Custom Material UI Dark Mode Title Bar (replaces native Windows title bar)
        self.render_custom_title_bar(ctx);

        // Left Navigation Sidebar
        self.render_sidebar(ctx);

        // Right Collapsible Live Log Panel (collapsed to a slim rail by default)
        log_panel::render_log_panel(
            ctx,
            &mut self.show_log_panel,
            &mut self.log_panel_state,
            &self.progress,
            &self.log_buffer,
        );

        // Central Main Workspace
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(theme::BG_DARK)
                    .inner_margin(Margin::same(16)),
            )
            .show(ctx, |ui| {
                self.render_notification_banner(ui);

                match self.active_tab {
                    NavTab::Dashboard => {
                        if let Some(action) = dashboard::render_dashboard(
                            ui,
                            &mut self.dashboard_state,
                            &self.plans,
                            &self.progress,
                        ) {
                            match action {
                                DashboardAction::JumpToPlanner(plan_id) => {
                                    if let Some(id) = plan_id {
                                        self.planner_state.select_plan(id);
                                    }
                                    self.active_tab = NavTab::Planner;
                                }
                            }
                        }
                    }
                    NavTab::Planner => {
                        let actions = planner::render_planner(
                            ui,
                            &mut self.planner_state,
                            &self.plans,
                            &self.skills,
                            &self.progress,
                            &self.pending_actions,
                            self.paused_session.as_ref(),
                            &self.youtube_playlists,
                        );
                        for action in actions {
                            match action {
                                PlannerAction::Command(cmd) => self.send_command(cmd),
                                PlannerAction::GenerateEpisodeVideo {
                                    plan_id,
                                    episode_id,
                                    dry_run,
                                    force_regenerate,
                                } => self.send_command(EngineCommand::GenerateEpisodeVideo {
                                    plan_id,
                                    episode_id,
                                    dry_run,
                                    force_regenerate,
                                }),
                                PlannerAction::RegenerateEpisodeOutline {
                                    plan_id,
                                    episode_id,
                                    dry_run,
                                } => self.send_command(EngineCommand::RegenerateEpisodeOutline {
                                    plan_id,
                                    episode_id,
                                    dry_run,
                                }),
                                PlannerAction::RegenerateEpisodeNarration {
                                    plan_id,
                                    episode_id,
                                    dry_run,
                                } => {
                                    self.send_command(EngineCommand::RegenerateEpisodeNarration {
                                        plan_id,
                                        episode_id,
                                        dry_run,
                                    })
                                }
                                PlannerAction::UpdateEpisodeVideoFormat {
                                    plan_id,
                                    episode_id,
                                    video_format,
                                } => {
                                    if let Some(plan) =
                                        self.plans.iter_mut().find(|p| p.id == plan_id)
                                    {
                                        if let Some(ep) =
                                            plan.episodes.iter_mut().find(|e| e.id == episode_id)
                                        {
                                            ep.video_format = video_format;
                                            let ep_idx = ep.index;
                                            let plan_clone = plan.clone();
                                            match self.storage.upsert_plan(&plan_clone) {
                                                Ok(_) => {
                                                    self.planner_state.invalidate_inspector_cache();
                                                    self.notification = Some(ToastNotification {
                                                        is_error: false,
                                                        message: format!(
                                                            "Đã đổi định dạng Tập #{ep_idx:02} sang {}.",
                                                            video_format.label()
                                                        ),
                                                    });
                                                }
                                                Err(err) => {
                                                    self.notification = Some(ToastNotification {
                                                        is_error: true,
                                                        message: format!(
                                                            "Lỗi lưu định dạng video: {err}"
                                                        ),
                                                    });
                                                }
                                            }
                                        }
                                    }
                                }
                                PlannerAction::QueryTikTokCreatorInfo => {
                                    self.send_command(EngineCommand::QueryTikTokCreatorInfo);
                                }
                                PlannerAction::UpdatePlanPlaylist {
                                    plan_id,
                                    playlist_id,
                                } => {
                                    if let Some(plan) =
                                        self.plans.iter_mut().find(|p| p.id == plan_id)
                                    {
                                        plan.youtube_playlist_id = playlist_id.clone();
                                        let plan_clone = plan.clone();
                                        match self.storage.upsert_plan(&plan_clone) {
                                            Ok(_) => {
                                                let msg = match playlist_id.as_deref() {
                                                    Some(pid) => format!(
                                                        "Đã gắn YouTube Playlist ({pid}) cho series '{}'.",
                                                        plan_clone.name
                                                    ),
                                                    None => format!(
                                                        "Đã bỏ chọn YouTube Playlist cho series '{}'.",
                                                        plan_clone.name
                                                    ),
                                                };
                                                self.notification = Some(ToastNotification {
                                                    is_error: false,
                                                    message: msg,
                                                });
                                            }
                                            Err(err) => {
                                                self.notification = Some(ToastNotification {
                                                    is_error: true,
                                                    message: format!(
                                                        "Lỗi lưu YouTube Playlist: {err}"
                                                    ),
                                                });
                                            }
                                        }
                                    }
                                }
                                PlannerAction::PublishEpisodeToTikTok(req) => {
                                    self.send_command(EngineCommand::PublishEpisodeToTikTok(req));
                                }
                                PlannerAction::UpdateEpisodeSchedule {
                                    plan_id,
                                    episode_id,
                                    scheduled_date,
                                    scheduled_time,
                                } => {
                                    if let Some(plan) =
                                        self.plans.iter_mut().find(|p| p.id == plan_id)
                                    {
                                        let target_info = plan
                                            .episodes
                                            .iter()
                                            .find(|e| e.id == episode_id)
                                            .map(|ep| {
                                                (
                                                    ep.index,
                                                    ep.scheduled_date.trim().to_string(),
                                                    ep.effective_scheduled_time(),
                                                )
                                            });
                                        if let Some((ep_index, old_date, old_time)) = target_info {
                                            let new_date = scheduled_date.trim().to_string();
                                            let new_time = normalize_hh_mm(&scheduled_time)
                                                .unwrap_or_else(|| old_time.clone());
                                            let date_changed = old_date != new_date;
                                            let time_changed = old_time != new_time;

                                            if date_changed || time_changed {
                                                let cascaded_count = if ep_index == 1 {
                                                    plan.cascade_timeline_from_first_episode(
                                                        &new_date,
                                                        if time_changed {
                                                            Some(new_time.as_str())
                                                        } else {
                                                            None
                                                        },
                                                    )
                                                } else {
                                                    if let Some(ep) = plan
                                                        .episodes
                                                        .iter_mut()
                                                        .find(|e| e.id == episode_id)
                                                    {
                                                        ep.scheduled_date = new_date.clone();
                                                        ep.scheduled_time = new_time.clone();
                                                    }
                                                    0
                                                };

                                                let plan_clone = plan.clone();
                                                match self.storage.upsert_plan(&plan_clone) {
                                                    Ok(_) => {
                                                        self.planner_state
                                                            .invalidate_inspector_cache();
                                                        self.send_command(
                                                            EngineCommand::NotifyScheduleChanged,
                                                        );
                                                        let msg = if ep_index == 1
                                                            && cascaded_count > 0
                                                        {
                                                            format!(
                                                                "Đã cập nhật Tập #01 ({new_date} {new_time}) và tự động điều chỉnh timeline cho {cascaded_count} tập (+1 ngày/tập)."
                                                            )
                                                        } else {
                                                            format!(
                                                                "Đã cập nhật lịch đăng Tập #{ep_index:02}: {new_date} {new_time}"
                                                            )
                                                        };
                                                        self.log_buffer.push(LogEntry::new(
                                                            LogLevel::Success,
                                                            "Kế hoạch",
                                                            &msg,
                                                        ));
                                                        self.notification =
                                                            Some(ToastNotification {
                                                                is_error: false,
                                                                message: msg,
                                                            });
                                                    }
                                                    Err(err) => {
                                                        self.notification =
                                                            Some(ToastNotification {
                                                                is_error: true,
                                                                message: format!(
                                                                    "Lỗi khi lưu lịch đăng vào SQLite: {err}"
                                                                ),
                                                            });
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                                PlannerAction::SaveEpisode { plan_id, episode } => {
                                    if let Some(plan) =
                                        self.plans.iter_mut().find(|p| p.id == plan_id)
                                    {
                                        let mut updated_episode = episode.clone();
                                        updated_episode.scheduled_date =
                                            updated_episode.scheduled_date.trim().to_string();
                                        let mut date_changed = false;
                                        let mut time_changed = false;

                                        if let Some(ep) =
                                            plan.episodes.iter_mut().find(|e| e.id == episode.id)
                                        {
                                            let old_date = ep.scheduled_date.trim().to_string();
                                            let old_time = ep.effective_scheduled_time();
                                            let new_time =
                                                normalize_hh_mm(&updated_episode.scheduled_time)
                                                    .unwrap_or_else(|| old_time.clone());
                                            updated_episode.scheduled_time = new_time.clone();
                                            date_changed =
                                                old_date != updated_episode.scheduled_date;
                                            time_changed = old_time != new_time;
                                            *ep = updated_episode.clone();
                                        }

                                        let cascaded_count = if updated_episode.index == 1
                                            && (date_changed || time_changed)
                                        {
                                            plan.cascade_timeline_from_first_episode(
                                                &updated_episode.scheduled_date,
                                                if time_changed {
                                                    Some(updated_episode.scheduled_time.as_str())
                                                } else {
                                                    None
                                                },
                                            )
                                        } else {
                                            0
                                        };

                                        let plan_clone = plan.clone();
                                        match self.storage.upsert_plan(&plan_clone) {
                                            Ok(_) => {
                                                self.planner_state.invalidate_inspector_cache();
                                                self.send_command(
                                                    EngineCommand::NotifyScheduleChanged,
                                                );
                                                let (log_msg, toast_msg) = if updated_episode.index
                                                    == 1
                                                    && cascaded_count > 0
                                                {
                                                    let msg = format!(
                                                        "Đã lưu Tập #01 và tự động cập nhật timeline cho {cascaded_count} tập (+1 ngày/tập)."
                                                    );
                                                    (msg.clone(), msg)
                                                } else {
                                                    (
                                                        format!(
                                                            "Đã lưu chỉnh sửa Tập #{:02}: {}",
                                                            updated_episode.index,
                                                            updated_episode.title
                                                        ),
                                                        format!(
                                                            "Đã lưu chỉnh sửa Tập #{:02}",
                                                            updated_episode.index
                                                        ),
                                                    )
                                                };
                                                self.log_buffer.push(LogEntry::new(
                                                    LogLevel::Success,
                                                    "Kế hoạch",
                                                    log_msg,
                                                ));
                                                self.notification = Some(ToastNotification {
                                                    is_error: false,
                                                    message: toast_msg,
                                                });
                                            }
                                            Err(err) => {
                                                self.notification = Some(ToastNotification {
                                                    is_error: true,
                                                    message: format!(
                                                        "Lỗi khi lưu tập vào ổ đĩa: {err}"
                                                    ),
                                                });
                                            }
                                        }
                                    }
                                }
                                PlannerAction::DeletePlan(plan_id) => {
                                    match self.storage.delete_plan(&plan_id) {
                                        Ok(updated_plans) => {
                                            self.plans = updated_plans;
                                            self.planner_state.selected_plan_id =
                                                self.plans.first().map(|p| p.id.clone());
                                            self.planner_state.selected_episode_id = None;
                                            self.send_command(
                                                EngineCommand::NotifyScheduleChanged,
                                            );
                                            self.notification = Some(ToastNotification {
                                                is_error: false,
                                                message: "Đã xóa kế hoạch series.".to_string(),
                                            });
                                        }
                                        Err(err) => {
                                            self.notification = Some(ToastNotification {
                                                is_error: true,
                                                message: format!("Không thể xóa kế hoạch: {err}"),
                                            });
                                        }
                                    }
                                }
                            }
                        }
                    }
                    NavTab::Skills => {
                        let actions = skills::render_skills(
                            ui,
                            &mut self.skills_state,
                            &self.skills,
                            &self.pending_actions,
                        );
                        for action in actions {
                            match action {
                                SkillsAction::SaveSkill(skill) => {
                                    let skill_name = skill.name.clone();
                                    let skill_id = skill.id.clone();
                                    match self.storage.upsert_skill(skill) {
                                        Ok(updated) => {
                                            self.skills = updated;
                                            if let Some(saved) =
                                                self.skills.iter().find(|s| s.id == skill_id)
                                            {
                                                self.skills_state.select_skill(saved);
                                            }
                                            let msg = format!("Đã lưu AI Skill '{skill_name}'.");
                                            self.log_buffer.push(LogEntry::new(
                                                LogLevel::Success,
                                                "Skills",
                                                &msg,
                                            ));
                                            self.notification = Some(ToastNotification {
                                                is_error: false,
                                                message: msg,
                                            });
                                        }
                                        Err(err) => {
                                            let msg = format!("Lỗi lưu AI Skill: {err}");
                                            self.log_buffer.push(LogEntry::new(
                                                LogLevel::Error,
                                                "Skills",
                                                &msg,
                                            ));
                                            self.notification = Some(ToastNotification {
                                                is_error: true,
                                                message: msg,
                                            });
                                        }
                                    }
                                }
                                SkillsAction::DeleteSkill(skill_id) => {
                                    match self.storage.delete_skill(&skill_id) {
                                        Ok(updated) => {
                                            self.skills = updated;
                                            self.skills_state.selected_skill_id =
                                                self.skills.first().map(|s| s.id.clone());
                                            self.skills_state.invalidate_editor_cache();
                                            let msg = "Đã xóa AI Skill.".to_string();
                                            self.log_buffer.push(LogEntry::new(
                                                LogLevel::Info,
                                                "Skills",
                                                &msg,
                                            ));
                                            self.notification = Some(ToastNotification {
                                                is_error: false,
                                                message: msg,
                                            });
                                        }
                                        Err(err) => {
                                            let msg = format!("Không thể xóa AI Skill: {err}");
                                            self.log_buffer.push(LogEntry::new(
                                                LogLevel::Error,
                                                "Skills",
                                                &msg,
                                            ));
                                            self.notification = Some(ToastNotification {
                                                is_error: true,
                                                message: msg,
                                            });
                                        }
                                    }
                                }
                                SkillsAction::ToggleSkill { id, enabled } => {
                                    if let Some(mut skill) =
                                        self.skills.iter().find(|s| s.id == id).cloned()
                                    {
                                        skill.enabled = enabled;
                                        skill.updated_at =
                                            Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
                                        let skill_name = skill.name.clone();
                                        match self.storage.upsert_skill(skill) {
                                            Ok(updated) => {
                                                self.skills = updated;
                                                self.log_buffer.push(LogEntry::new(
                                                    LogLevel::Info,
                                                    "Skills",
                                                    format!(
                                                        "{} AI Skill '{}'.",
                                                        if enabled { "Đã bật" } else { "Đã tắt" },
                                                        skill_name
                                                    ),
                                                ));
                                            }
                                            Err(err) => {
                                                self.notification = Some(ToastNotification {
                                                    is_error: true,
                                                    message: format!(
                                                        "Lỗi cập nhật trạng thái AI Skill: {err}"
                                                    ),
                                                });
                                            }
                                        }
                                    }
                                }
                                SkillsAction::ImportFromUrl(url) => {
                                    self.send_command(EngineCommand::ImportSkillFromUrl { url });
                                }
                                SkillsAction::ImportFromLocalFile(path_str) => {
                                    let trimmed = path_str.trim();
                                    let path = Path::new(trimmed);
                                    match fs::read_to_string(path) {
                                        Ok(raw) if !raw.trim().is_empty() => {
                                            let skill = storage::parse_skill_markdown(
                                                &raw,
                                                Some(trimmed.to_string()),
                                            );
                                            let skill_name = skill.name.clone();
                                            let skill_id = skill.id.clone();
                                            match self.storage.upsert_skill(skill) {
                                                Ok(updated) => {
                                                    self.skills = updated;
                                                    if let Some(saved) = self
                                                        .skills
                                                        .iter()
                                                        .find(|s| s.id == skill_id)
                                                    {
                                                        self.skills_state.select_skill(saved);
                                                    }
                                                    let msg = format!(
                                                        "Đã nạp AI Skill '{skill_name}' từ file cục bộ."
                                                    );
                                                    self.log_buffer.push(LogEntry::new(
                                                        LogLevel::Success,
                                                        "Skills",
                                                        &msg,
                                                    ));
                                                    self.notification = Some(ToastNotification {
                                                        is_error: false,
                                                        message: msg,
                                                    });
                                                }
                                                Err(err) => {
                                                    let msg = format!(
                                                        "Lỗi lưu AI Skill vừa nạp: {err}"
                                                    );
                                                    self.log_buffer.push(LogEntry::new(
                                                        LogLevel::Error,
                                                        "Skills",
                                                        &msg,
                                                    ));
                                                    self.notification = Some(ToastNotification {
                                                        is_error: true,
                                                        message: msg,
                                                    });
                                                }
                                            }
                                        }
                                        Ok(_) => {
                                            let msg =
                                                format!("File '{trimmed}' đang trống.");
                                            self.notification = Some(ToastNotification {
                                                is_error: true,
                                                message: msg,
                                            });
                                        }
                                        Err(err) => {
                                            let msg = format!(
                                                "Không thể đọc file '{trimmed}': {err}"
                                            );
                                            self.log_buffer.push(LogEntry::new(
                                                LogLevel::Error,
                                                "Skills",
                                                &msg,
                                            ));
                                            self.notification = Some(ToastNotification {
                                                is_error: true,
                                                message: msg,
                                            });
                                        }
                                    }
                                }
                            }
                        }
                    }
                    NavTab::Settings => {
                        let actions = settings::render_settings(
                            ui,
                            &mut self.settings_state,
                            &self.gemini_models,
                            &self.progress,
                            &self.pending_actions,
                        );
                        for action in actions {
                            match action {
                                SettingsAction::Command(cmd) => self.send_command(cmd),
                                SettingsAction::LoadYoutubeCredentialsFile => {
                                    let path_str = self
                                        .settings_state
                                        .draft
                                        .youtube_credentials_path
                                        .trim()
                                        .to_string();
                                    if path_str.is_empty() {
                                        let msg = "Đường dẫn file OAuth JSON đang trống.".to_string();
                                        self.log_buffer.push(LogEntry::new(
                                            LogLevel::Warning,
                                            "YouTube/OAuth",
                                            &msg,
                                        ));
                                        self.notification = Some(ToastNotification {
                                            is_error: true,
                                            message: msg,
                                        });
                                        continue;
                                    }

                                    match storage::load_youtube_oauth_credentials_file(Path::new(
                                        &path_str,
                                    )) {
                                        Ok(creds) => {
                                            self.settings_state.draft.youtube_client_id =
                                                creds.client_id;
                                            self.settings_state.draft.youtube_client_secret =
                                                creds.client_secret;
                                            self.settings_state.dirty = false;
                                            let updated = self.settings_state.draft.clone();
                                            self.send_command(EngineCommand::UpdateSettings(
                                                updated,
                                            ));
                                            let msg = format!(
                                                "Đã nạp OAuth2 Client ID & Secret từ '{path_str}' và lưu cài đặt."
                                            );
                                            self.log_buffer.push(LogEntry::new(
                                                LogLevel::Success,
                                                "YouTube/OAuth",
                                                &msg,
                                            ));
                                            self.notification = Some(ToastNotification {
                                                is_error: false,
                                                message: msg,
                                            });
                                        }
                                        Err(err) => {
                                            let msg = format!("Lỗi nạp file OAuth JSON: {err}");
                                            self.log_buffer.push(LogEntry::new(
                                                LogLevel::Error,
                                                "YouTube/OAuth",
                                                &msg,
                                            ));
                                            self.notification = Some(ToastNotification {
                                                is_error: true,
                                                message: msg,
                                            });
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            });

        // Borderless edge/corner resize support when not maximized
        handle_borderless_resize(ctx);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        crate::services::cit_sidecar::stop_sidecar(None);
    }
}

impl Drop for AutoYouTubeApp {
    fn drop(&mut self) {
        crate::services::cit_sidecar::stop_sidecar(None);
    }
}
