use std::collections::HashSet;
use std::path::Path;

use eframe::egui::{self, CornerRadius, Margin, RichText, Stroke};

use crate::models::{
    AppSettings, CitSidecarStatus, CitVoiceInfo, EngineCommand, GeminiBackend, GeminiModelCache,
    PendingAction, PipelineProgress, VideoPrivacy, DEFAULT_CIT_VOICE_URL, DEFAULT_GEMINI_CLI_PATH,
};
use crate::services::cit_sidecar;
use crate::ui::theme::{self, ActionButtonKind, ResponseCursorExt};

const PRESET_GEMINI_MODELS: &[&str] = &[
    "gemini-2.5-flash",
    "gemini-2.5-pro",
    "gemini-2.0-flash",
];

const PRESET_CLI_MODELS: &[&str] = &[
    "gemini-2.5-pro",
    "gemini-2.5-flash",
    "gemini-2.0-flash",
];

pub enum SettingsAction {
    Command(EngineCommand),
    LoadYoutubeCredentialsFile,
}

fn is_known_model(
    backend: GeminiBackend,
    model: &str,
    cache: &GeminiModelCache,
) -> bool {
    let trimmed = model.trim();
    match backend {
        GeminiBackend::Cli => {
            trimmed.is_empty()
                || trimmed.eq_ignore_ascii_case("auto")
                || PRESET_CLI_MODELS.contains(&trimmed)
        }
        GeminiBackend::ApiKey => {
            if !cache.models.is_empty() {
                cache.models.iter().any(|m| m.id == trimmed)
            } else {
                PRESET_GEMINI_MODELS.contains(&trimmed)
            }
        }
    }
}

pub struct SettingsState {
    pub draft: AppSettings,
    pub show_gemini_key: bool,
    pub show_youtube_api_key: bool,
    pub show_youtube_client_secret: bool,
    pub show_redis_password: bool,
    pub show_tiktok_client_secret: bool,
    pub custom_model_mode: bool,
    pub cit_voices: Vec<CitVoiceInfo>,
    pub cit_engine_summary: String,
    pub cit_sidecar_status: CitSidecarStatus,
    pub dirty: bool,
}

impl SettingsState {
    pub fn from_settings(settings: &AppSettings, gemini_models: &GeminiModelCache) -> Self {
        let custom_model_mode = !is_known_model(
            settings.gemini_backend,
            settings.gemini_model.as_str(),
            gemini_models,
        );
        Self {
            draft: settings.clone(),
            show_gemini_key: false,
            show_youtube_api_key: false,
            show_youtube_client_secret: false,
            show_redis_password: false,
            show_tiktok_client_secret: false,
            custom_model_mode,
            cit_voices: Vec::new(),
            cit_engine_summary: String::new(),
            cit_sidecar_status: cit_sidecar::current_status(),
            dirty: false,
        }
    }

    pub fn sync_from_engine(
        &mut self,
        settings: &AppSettings,
        gemini_models: &GeminiModelCache,
    ) {
        self.draft = settings.clone();
        self.custom_model_mode = !is_known_model(
            settings.gemini_backend,
            settings.gemini_model.as_str(),
            gemini_models,
        );
        self.dirty = false;
    }

    pub fn sync_gemini_models(&mut self, gemini_models: &GeminiModelCache) {
        self.custom_model_mode = !is_known_model(
            self.draft.gemini_backend,
            self.draft.gemini_model.as_str(),
            gemini_models,
        );
    }

    pub fn sync_cit_voices(&mut self, voices: Vec<CitVoiceInfo>, engine_summary: String) {
        self.cit_voices = voices;
        self.cit_engine_summary = engine_summary;
    }
}

pub fn render_settings(
    ui: &mut egui::Ui,
    state: &mut SettingsState,
    _gemini_models: &GeminiModelCache,
    progress: &PipelineProgress,
    pending_actions: &HashSet<PendingAction>,
) -> Vec<SettingsAction> {
    let mut actions = Vec::new();
    let is_busy = progress.state.is_busy();

    // Header + Sticky Save CTA (Row 1: Title + Save button right-first, Row 2: wrapped subtitle)
    theme::horizontal_split_row(
        ui,
        |ui| {
            if ui
                .add(theme::primary_button(format!(
                    "{} Lưu cài đặt",
                    egui_phosphor::regular::FLOPPY_DISK
                )))
                .with_action_cursor()
                .clicked()
            {
                actions.push(SettingsAction::Command(EngineCommand::UpdateSettings(
                    state.draft.clone(),
                )));
                state.dirty = false;
            }
            if state.dirty {
                theme::status_pill(ui, "Chưa lưu thay đổi", theme::ACCENT_AMBER);
            }
        },
        |ui| {
            ui.add(
                egui::Label::new(
                    RichText::new(format!(
                        "{} Cài đặt API & Hệ thống",
                        egui_phosphor::regular::GEAR
                    ))
                    .size(22.0)
                    .strong()
                    .color(theme::TEXT_PRIMARY),
                )
                .truncate(),
            );
        },
    );
    ui.add(
        egui::Label::new(
            RichText::new(
                "Cấu hình khóa API Gemini AI, Google YouTube Data API v3 (OAuth2), RedisMQ lập lịch chạy ngầm và thông số render video.",
            )
            .size(12.5)
            .color(theme::TEXT_SECONDARY),
        )
        .wrap(),
    );

    ui.add_space(12.0);

    egui::ScrollArea::vertical()
        .id_salt("settings_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            // Card 1: Gemini AI
            theme::card_frame().show(ui, |ui| {
                theme::horizontal_split_row(
                    ui,
                    |ui| match state.draft.gemini_backend {
                        GeminiBackend::Cli => {
                            if state.draft.has_gemini_configured() {
                                theme::status_pill(ui, "agy CLI", theme::ACCENT_EMERALD);
                            } else {
                                theme::status_pill(ui, "Thiếu đường dẫn CLI", theme::ACCENT_AMBER);
                            }
                        }
                        GeminiBackend::ApiKey => {
                            if state.draft.has_gemini_key() {
                                theme::status_pill(ui, "Đã nhập API Key", theme::ACCENT_EMERALD);
                            } else {
                                theme::status_pill(ui, "Chưa có API Key", theme::ACCENT_AMBER);
                            }
                        }
                    },
                    |ui| {
                        ui.add(
                            egui::Label::new(
                                RichText::new(format!(
                                    "{} Gemini AI",
                                    egui_phosphor::fill::SPARKLE
                                ))
                                .size(16.0)
                                .strong()
                                .color(theme::ACCENT_INDIGO),
                            )
                            .truncate(),
                        );
                    },
                );
                ui.add_space(10.0);

                egui::Grid::new("gemini_settings_grid")
                    .num_columns(2)
                    .spacing([14.0, 10.0])
                    .min_col_width(175.0)
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new("Nguồn kết nối (Backend)").color(theme::TEXT_SECONDARY),
                        );
                        ui.horizontal_wrapped(|ui| {
                            theme::status_pill(
                                ui,
                                &format!(
                                    "{} Antigravity CLI (agy) — duy nhất",
                                    egui_phosphor::regular::TERMINAL_WINDOW
                                ),
                                theme::ACCENT_SKY,
                            );
                        });
                        ui.end_row();

                        state.draft.gemini_backend = GeminiBackend::Cli;
                        {
                            ui.label(
                                RichText::new("Đường dẫn agy CLI").color(theme::TEXT_SECONDARY),
                            );
                            let cli_w = ui.available_width().clamp(160.0, 380.0);
                            if ui
                                .add(
                                    egui::TextEdit::singleline(&mut state.draft.gemini_cli_path)
                                        .hint_text(DEFAULT_GEMINI_CLI_PATH)
                                        .desired_width(cli_w),
                                )
                                .with_text_cursor()
                                .changed()
                            {
                                state.dirty = true;
                            }
                            ui.end_row();

                            ui.label(
                                RichText::new("Model CLI (tùy chọn)").color(theme::TEXT_SECONDARY),
                            );
                            ui.horizontal_wrapped(|ui| {
                                let trimmed_model = state.draft.gemini_model.trim().to_string();
                                let is_auto_model = trimmed_model.is_empty()
                                    || trimmed_model.eq_ignore_ascii_case("auto");
                                let selected_text = if state.custom_model_mode {
                                    "Tùy chỉnh..."
                                } else if is_auto_model {
                                    "Mặc định agy CLI (Auto)"
                                } else {
                                    trimmed_model.as_str()
                                };

                                egui::ComboBox::from_id_salt("gemini_cli_model_combo")
                                    .width(260.0)
                                    .selected_text(selected_text)
                                    .show_ui(ui, |ui| {
                                        if ui
                                            .selectable_label(
                                                !state.custom_model_mode && is_auto_model,
                                                "Mặc định agy CLI (Auto)",
                                            )
                                            .with_action_cursor()
                                            .clicked()
                                        {
                                            state.draft.gemini_model.clear();
                                            state.custom_model_mode = false;
                                            state.dirty = true;
                                        }
                                        for &model in PRESET_CLI_MODELS {
                                            let is_sel = !state.custom_model_mode
                                                && trimmed_model == model;
                                            if ui
                                                .selectable_label(is_sel, model)
                                                .with_action_cursor()
                                                .clicked()
                                            {
                                                state.draft.gemini_model = model.to_string();
                                                state.custom_model_mode = false;
                                                state.dirty = true;
                                            }
                                        }
                                        if ui
                                            .selectable_label(
                                                state.custom_model_mode,
                                                "Tùy chỉnh...",
                                            )
                                            .with_action_cursor()
                                            .clicked()
                                        {
                                            state.custom_model_mode = true;
                                        }
                                    })
                                    .response
                                    .with_action_cursor();

                                if state.custom_model_mode {
                                    let resp = ui
                                        .add(
                                            egui::TextEdit::singleline(
                                                &mut state.draft.gemini_model,
                                            )
                                            .hint_text("Để trống = auto, hoặc slug từ `agy models`")
                                            .desired_width(220.0),
                                        )
                                        .with_text_cursor();
                                    if resp.changed() {
                                        state.dirty = true;
                                    }
                                }
                            });
                            ui.end_row();
                        }
                    });

                if state.draft.gemini_backend == GeminiBackend::Cli {
                    ui.add_space(10.0);

                    ui.label(
                        RichText::new("System Prompt Bước 1 (Sinh Metadata JSON)")
                            .size(12.5)
                            .strong()
                            .color(theme::TEXT_SECONDARY),
                    );
                    ui.add_space(4.0);
                    let prompt_w = ui.available_width().max(260.0);
                    if ui
                        .add(
                            egui::TextEdit::multiline(&mut state.draft.cli_system_prompt_metadata)
                                .desired_rows(4)
                                .desired_width(prompt_w)
                                .hint_text("Hướng dẫn hệ thống cho agy CLI ở Bước 1 (sinh kế hoạch & kịch bản JSON)..."),
                        )
                        .with_text_cursor()
                        .changed()
                    {
                        state.dirty = true;
                    }

                    ui.add_space(10.0);
                    if ui
                        .checkbox(
                            &mut state.draft.cli_enable_video_pass,
                            RichText::new(
                                "Bật Bước 2: gọi agy CLI tự code cảnh Remotion từ Metadata JSON",
                            )
                            .size(12.5)
                            .strong()
                            .color(theme::TEXT_PRIMARY),
                        )
                        .with_action_cursor()
                        .changed()
                    {
                        state.dirty = true;
                    }

                    ui.add_space(6.0);
                    ui.label(
                        RichText::new("System Prompt Bước 2 (Biến Metadata JSON → Video Remotion)")
                            .size(12.5)
                            .strong()
                            .color(theme::TEXT_SECONDARY),
                    );
                    ui.add_space(4.0);
                    ui.add_enabled_ui(state.draft.cli_enable_video_pass, |ui| {
                        let prompt2_w = ui.available_width().max(260.0);
                        if ui
                            .add(
                                egui::TextEdit::multiline(&mut state.draft.cli_system_prompt_video)
                                    .desired_rows(5)
                                    .desired_width(prompt2_w)
                                    .hint_text("Hướng dẫn hệ thống cho agy CLI ở Bước 2 (đọc ep_XX_metadata.json và viết GeneratedEpisode.tsx)..."),
                            )
                            .with_text_cursor()
                            .changed()
                        {
                            state.dirty = true;
                        }
                    });

                    ui.add_space(10.0);
                    egui::Frame::new()
                        .fill(theme::ACCENT_SKY.gamma_multiply(0.10))
                        .stroke(Stroke::new(1.0_f32, theme::ACCENT_SKY.gamma_multiply(0.35)))
                        .corner_radius(CornerRadius::same(7))
                        .inner_margin(Margin::symmetric(10, 8))
                        .show(ui, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(
                                    RichText::new(egui_phosphor::regular::TERMINAL_WINDOW)
                                        .color(theme::ACCENT_SKY),
                                );
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(
                                            "Dùng Antigravity CLI (`agy`) 2 bước: Bước 1 sinh Metadata JSON + kịch bản → Bước 2 đọc `ep_XX_metadata.json`, tự code `GeneratedEpisode.tsx`, kiểm tra `tsc --noEmit` rồi render Remotion 16:9 (tự dự phòng về `AutoEpisodeVideo` nếu lỗi). Nếu chưa đăng nhập, chạy `agy` một lần trong terminal.",
                                        )
                                        .size(12.0)
                                        .color(theme::TEXT_SECONDARY),
                                    )
                                    .wrap(),
                                );
                            });
                        });
                }

                ui.add_space(10.0);
                ui.horizontal_wrapped(|ui| {
                    let testing_gemini = pending_actions.contains(&PendingAction::TestGemini);
                    let test_btn_label = format!(
                        "{} Kiểm tra kết nối agy CLI",
                        egui_phosphor::regular::PLUGS_CONNECTED
                    );
                    if theme::loading_button(
                        ui,
                        !is_busy && state.draft.has_gemini_configured(),
                        testing_gemini,
                        test_btn_label,
                        "Đang kiểm tra agy...",
                        ActionButtonKind::Secondary,
                    )
                    .clicked()
                    {
                        actions.push(SettingsAction::Command(EngineCommand::UpdateSettings(
                            state.draft.clone(),
                        )));
                        actions.push(SettingsAction::Command(
                            EngineCommand::TestGeminiConnection,
                        ));
                        state.dirty = false;
                    }
                    ui.add(
                        egui::Label::new(
                            RichText::new(
                                "Tự động lưu cấu hình hiện tại và chạy lệnh kiểm tra nhanh qua Antigravity CLI (agy).",
                            )
                            .size(11.5)
                            .color(theme::TEXT_MUTED),
                        )
                        .wrap(),
                    );
                });
            });

            ui.add_space(12.0);

            // Card 2: Google YouTube Data API v3
            theme::card_frame().show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(format!(
                            "{} Google YouTube Data API v3",
                            egui_phosphor::fill::YOUTUBE_LOGO
                        ))
                        .size(16.0)
                        .strong()
                        .color(theme::ACCENT_YOUTUBE),
                    );
                    let cred_path = state.draft.youtube_credentials_path.trim();
                    if !cred_path.is_empty() && Path::new(cred_path).exists() {
                        let has_client = !state.draft.youtube_client_id.trim().is_empty()
                            && !state.draft.youtube_client_secret.trim().is_empty();
                        if has_client {
                            theme::status_pill(ui, "Đã nạp JSON OAuth", theme::ACCENT_EMERALD);
                        } else {
                            theme::status_pill(ui, "Đã phát hiện JSON", theme::ACCENT_SKY);
                        }
                    }
                    if state.draft.has_youtube_oauth() {
                        let label = if state.draft.youtube_channel_name.trim().is_empty() {
                            "Đã kết nối YouTube OAuth".to_string()
                        } else {
                            format!("Kênh: {}", state.draft.youtube_channel_name)
                        };
                        theme::status_pill(ui, &label, theme::ACCENT_EMERALD);
                    } else {
                        theme::status_pill(ui, "Chưa kết nối OAuth", theme::ACCENT_AMBER);
                    }
                });
                ui.add_space(10.0);

                egui::Grid::new("youtube_settings_grid")
                    .num_columns(2)
                    .spacing([14.0, 10.0])
                    .min_col_width(175.0)
                    .show(ui, |ui| {
                        ui.label(RichText::new("YouTube API Key").color(theme::TEXT_SECONDARY));
                        ui.horizontal(|ui| {
                            let key_w = (ui.available_width() - 48.0).clamp(160.0, 380.0);
                            let resp = ui
                                .add(
                                    egui::TextEdit::singleline(&mut state.draft.youtube_api_key)
                                        .password(!state.show_youtube_api_key)
                                        .hint_text("AIzaSy... (tùy chọn)")
                                        .desired_width(key_w),
                                )
                                .with_text_cursor();
                            if resp.changed() {
                                state.dirty = true;
                            }
                            let eye_icon = if state.show_youtube_api_key {
                                egui_phosphor::regular::EYE_SLASH
                            } else {
                                egui_phosphor::regular::EYE
                            };
                            if ui
                                .add(theme::secondary_button(eye_icon))
                                .with_action_cursor()
                                .on_hover_text("Hiện / Ẩn YouTube API Key")
                                .clicked()
                            {
                                state.show_youtube_api_key = !state.show_youtube_api_key;
                            }
                        });
                        ui.end_row();

                        ui.label(RichText::new("File OAuth JSON").color(theme::TEXT_SECONDARY));
                        ui.horizontal_wrapped(|ui| {
                            let path_w = (ui.available_width() - 130.0).clamp(160.0, 340.0);
                            let resp = ui
                                .add(
                                    egui::TextEdit::singleline(
                                        &mut state.draft.youtube_credentials_path,
                                    )
                                    .hint_text("data/credentials/yt-v3.json")
                                    .desired_width(path_w),
                                )
                                .with_text_cursor();
                            if resp.changed() {
                                state.dirty = true;
                            }
                            if ui
                                .add(theme::secondary_button(format!(
                                    "{} Nạp từ JSON",
                                    egui_phosphor::regular::FILE_ARROW_UP
                                )))
                                .with_action_cursor()
                                .on_hover_text(
                                    "Đọc Client ID & Client Secret từ file Google OAuth JSON và lưu cài đặt",
                                )
                                .clicked()
                            {
                                actions.push(SettingsAction::LoadYoutubeCredentialsFile);
                            }
                        });
                        ui.end_row();

                        ui.label(RichText::new("OAuth2 Client ID").color(theme::TEXT_SECONDARY));
                        let client_id_w = ui.available_width().clamp(160.0, 420.0);
                        if ui
                            .add(
                                egui::TextEdit::singleline(&mut state.draft.youtube_client_id)
                                    .hint_text("xxxx.apps.googleusercontent.com")
                                    .desired_width(client_id_w),
                            )
                            .with_text_cursor()
                            .changed()
                        {
                            state.dirty = true;
                        }
                        ui.end_row();

                        ui.label(RichText::new("OAuth2 Client Secret").color(theme::TEXT_SECONDARY));
                        ui.horizontal(|ui| {
                            let secret_w = (ui.available_width() - 48.0).clamp(160.0, 380.0);
                            let resp = ui
                                .add(
                                    egui::TextEdit::singleline(&mut state.draft.youtube_client_secret)
                                        .password(!state.show_youtube_client_secret)
                                        .hint_text("GOCSPX-...")
                                        .desired_width(secret_w),
                                )
                                .with_text_cursor();
                            if resp.changed() {
                                state.dirty = true;
                            }
                            let eye_icon = if state.show_youtube_client_secret {
                                egui_phosphor::regular::EYE_SLASH
                            } else {
                                egui_phosphor::regular::EYE
                            };
                            if ui
                                .add(theme::secondary_button(eye_icon))
                                .with_action_cursor()
                                .on_hover_text("Hiện / Ẩn Client Secret")
                                .clicked()
                            {
                                state.show_youtube_client_secret =
                                    !state.show_youtube_client_secret;
                            }
                        });
                        ui.end_row();

                        ui.label(
                            RichText::new("Quyền riêng tư mặc định").color(theme::TEXT_SECONDARY),
                        );
                        egui::ComboBox::from_id_salt("youtube_privacy_combo")
                            .width(180.0)
                            .selected_text(state.draft.default_privacy.label())
                            .show_ui(ui, |ui| {
                                for &privacy in VideoPrivacy::all() {
                                    let desc = match privacy {
                                        VideoPrivacy::Private => "Private (Riêng tư)",
                                        VideoPrivacy::Unlisted => "Unlisted (Không công khai)",
                                        VideoPrivacy::Public => "Public (Công khai)",
                                    };
                                    if ui
                                        .selectable_value(
                                            &mut state.draft.default_privacy,
                                            privacy,
                                            desc,
                                        )
                                        .with_action_cursor()
                                        .changed()
                                    {
                                        state.dirty = true;
                                    }
                                }
                            })
                            .response
                            .with_action_cursor();
                        ui.end_row();
                    });

                ui.add_space(10.0);

                // Inline Redirect URI hint
                egui::Frame::new()
                    .fill(theme::ACCENT_SKY.gamma_multiply(0.10))
                    .stroke(Stroke::new(1.0_f32, theme::ACCENT_SKY.gamma_multiply(0.35)))
                    .corner_radius(CornerRadius::same(7))
                    .inner_margin(Margin::symmetric(10, 8))
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                RichText::new(egui_phosphor::regular::INFO)
                                    .color(theme::ACCENT_SKY),
                            );
                            ui.label(
                                RichText::new(
                                    "Thêm Authorized Redirect URI sau vào Google Cloud Console (OAuth 2.0 Client ID):",
                                )
                                .size(12.0)
                                .color(theme::TEXT_SECONDARY),
                            );
                            ui.add(
                                egui::Label::new(
                                    RichText::new("http://127.0.0.1:8765/oauth2callback")
                                        .monospace()
                                        .strong()
                                        .size(12.0)
                                        .color(theme::ACCENT_SKY),
                                )
                                .selectable(true),
                            );
                        });
                    });

                ui.add_space(10.0);
                ui.horizontal_wrapped(|ui| {
                    let yt_connecting = pending_actions.contains(&PendingAction::YoutubeOAuth);
                    if theme::loading_button(
                        ui,
                        !is_busy,
                        yt_connecting,
                        format!(
                            "{} Kết nối tài khoản YouTube (OAuth2)",
                            egui_phosphor::regular::SIGN_IN
                        ),
                        "Đang chờ đăng nhập YouTube...",
                        ActionButtonKind::Primary,
                    )
                    .clicked()
                    {
                        actions.push(SettingsAction::Command(EngineCommand::UpdateSettings(
                            state.draft.clone(),
                        )));
                        actions.push(SettingsAction::Command(EngineCommand::StartYoutubeOAuth));
                        state.dirty = false;
                    }
                    ui.add(
                        egui::Label::new(
                            RichText::new(
                                "Mở trình duyệt để cấp quyền tải video lên kênh YouTube của bạn.",
                            )
                            .size(11.5)
                            .color(theme::TEXT_MUTED),
                        )
                        .wrap(),
                    );
                });
            });

            ui.add_space(12.0);

            // Card 3: Video & System Configuration
            theme::card_frame().show(ui, |ui| {
                ui.label(
                    RichText::new(format!(
                        "{} Cấu hình Video & Hệ thống",
                        egui_phosphor::regular::SLIDERS_HORIZONTAL
                    ))
                    .size(16.0)
                    .strong()
                    .color(theme::TEXT_PRIMARY),
                );
                ui.add_space(10.0);

                egui::Grid::new("system_settings_grid")
                    .num_columns(2)
                    .spacing([14.0, 10.0])
                    .min_col_width(175.0)
                    .show(ui, |ui| {
                        ui.label(RichText::new("Thư mục xuất video").color(theme::TEXT_SECONDARY));
                        let out_w = ui.available_width().clamp(160.0, 360.0);
                        if ui
                            .add(
                                egui::TextEdit::singleline(&mut state.draft.output_dir)
                                    .hint_text("output")
                                    .desired_width(out_w),
                            )
                            .with_text_cursor()
                            .changed()
                        {
                            state.dirty = true;
                        }
                        ui.end_row();

                        ui.label(RichText::new("Đường dẫn FFmpeg").color(theme::TEXT_SECONDARY));
                        let ffmpeg_w = ui.available_width().clamp(160.0, 360.0);
                        if ui
                            .add(
                                egui::TextEdit::singleline(&mut state.draft.ffmpeg_path)
                                    .hint_text("ffmpeg")
                                    .desired_width(ffmpeg_w),
                            )
                            .with_text_cursor()
                            .changed()
                        {
                            state.dirty = true;
                        }
                        ui.end_row();

                        ui.label(RichText::new("TTS Engine").color(theme::TEXT_SECONDARY));
                        ui.horizontal_wrapped(|ui| {
                            theme::status_pill(
                                ui,
                                &format!(
                                    "{} CIT Voice Studio (Tích hợp chạy ngầm)",
                                    egui_phosphor::regular::WAVEFORM
                                ),
                                theme::ACCENT_SKY,
                            );

                            match &state.cit_sidecar_status {
                                CitSidecarStatus::Running { port, managed } => {
                                    let label = if *managed {
                                        format!(
                                            "{} Đang chạy ngầm (:{port})",
                                            egui_phosphor::fill::CIRCLE
                                        )
                                    } else {
                                        format!(
                                            "{} Đang kết nối (:{port})",
                                            egui_phosphor::fill::CIRCLE
                                        )
                                    };
                                    theme::status_pill(ui, &label, theme::ACCENT_EMERALD);
                                    let toggling_cit = pending_actions
                                        .contains(&PendingAction::ToggleCitSidecar);
                                    if *managed
                                        && theme::loading_button(
                                            ui,
                                            !is_busy,
                                            toggling_cit,
                                            format!(
                                                "{} Tắt ngầm",
                                                egui_phosphor::regular::STOP
                                            ),
                                            "Đang tắt...",
                                            ActionButtonKind::Secondary,
                                        )
                                        .on_hover_text(
                                            "Tắt tiến trình CIT Voice chạy ngầm để giải phóng RAM (sẽ tự bật lại khi cần)",
                                        )
                                        .clicked()
                                    {
                                        actions.push(SettingsAction::Command(
                                            EngineCommand::StopCitSidecar,
                                        ));
                                    }
                                }
                                CitSidecarStatus::Starting => {
                                    theme::status_pill(
                                        ui,
                                        &format!(
                                            "{} Đang khởi động ngầm...",
                                            egui_phosphor::regular::SPINNER
                                        ),
                                        theme::ACCENT_AMBER,
                                    );
                                }
                                CitSidecarStatus::Stopped => {
                                    theme::status_pill(
                                        ui,
                                        &format!("{} Đã dừng", egui_phosphor::regular::CIRCLE),
                                        theme::TEXT_MUTED,
                                    );
                                    let toggling_cit = pending_actions
                                        .contains(&PendingAction::ToggleCitSidecar);
                                    if theme::loading_button(
                                        ui,
                                        !is_busy,
                                        toggling_cit,
                                        format!(
                                            "{} Bật ngầm",
                                            egui_phosphor::regular::PLAY
                                        ),
                                        "Đang bật ngầm...",
                                        ActionButtonKind::Secondary,
                                    )
                                    .on_hover_text(
                                        "Khởi chạy ngầm CIT Voice Studio ngay trong nền ứng dụng",
                                    )
                                    .clicked()
                                    {
                                        actions.push(SettingsAction::Command(
                                            EngineCommand::StartCitSidecar {
                                                base_url: state.draft.cit_voice_url.clone(),
                                            },
                                        ));
                                    }
                                }
                                CitSidecarStatus::Unavailable(reason) => {
                                    theme::status_pill(
                                        ui,
                                        &format!(
                                            "{} Chưa cài .venv nội bộ",
                                            egui_phosphor::regular::WARNING
                                        ),
                                        theme::ACCENT_AMBER,
                                    );
                                    ui.label(
                                        RichText::new(reason)
                                            .size(11.0)
                                            .color(theme::TEXT_MUTED),
                                    );
                                }
                            }
                        });
                        ui.end_row();

                        ui.label(
                            RichText::new("CIT Voice Studio URL").color(theme::TEXT_SECONDARY),
                        );
                        ui.horizontal_wrapped(|ui| {
                            let cit_w = (ui.available_width() - 165.0).clamp(160.0, 260.0);
                            let resp = ui
                                .add(
                                    egui::TextEdit::singleline(&mut state.draft.cit_voice_url)
                                        .hint_text(DEFAULT_CIT_VOICE_URL)
                                        .desired_width(cit_w),
                                )
                                .with_text_cursor();
                            if resp.changed() {
                                state.dirty = true;
                            }
                            let testing_cit =
                                pending_actions.contains(&PendingAction::TestCitVoice);
                            if theme::loading_button(
                                ui,
                                !is_busy,
                                testing_cit,
                                format!(
                                    "{} Kiểm tra CIT Voice",
                                    egui_phosphor::regular::WAVEFORM
                                ),
                                "Đang kiểm tra CIT Voice...",
                                ActionButtonKind::Secondary,
                            )
                            .on_hover_text(
                                "Kiểm tra /health và tải danh sách giọng đọc từ CIT Voice Studio (/voices)",
                            )
                            .clicked()
                            {
                                actions.push(SettingsAction::Command(
                                    EngineCommand::TestCitVoiceConnection {
                                        base_url: state.draft.cit_voice_url.clone(),
                                    },
                                ));
                            }
                        });
                        ui.end_row();

                        ui.label(RichText::new("Giọng đọc TTS").color(theme::TEXT_SECONDARY));
                        ui.vertical(|ui| {
                            ui.horizontal_wrapped(|ui| {
                                let voice_w = ui.available_width().clamp(160.0, 260.0);
                                let resp = ui
                                    .add(
                                        egui::TextEdit::singleline(&mut state.draft.tts_voice)
                                            .hint_text("Hải Đăng (để trống = giọng mặc định model)")
                                            .desired_width(voice_w),
                                    )
                                    .with_text_cursor();
                                if resp.changed() {
                                    state.dirty = true;
                                }

                                if !state.cit_voices.is_empty() {
                                    let combo_label = if state.draft.tts_voice.trim().is_empty() {
                                        "Chọn giọng CIT..."
                                    } else {
                                        state.draft.tts_voice.as_str()
                                    };
                                    egui::ComboBox::from_id_salt("cit_voice_picker_combo")
                                        .width(190.0)
                                        .selected_text(combo_label)
                                        .show_ui(ui, |ui| {
                                            for voice in &state.cit_voices {
                                                let is_sel = state.draft.tts_voice == voice.id;
                                                let mut resp = ui
                                                    .selectable_label(is_sel, &voice.name)
                                                    .with_action_cursor();
                                                if !voice.description.is_empty() {
                                                    resp = resp.on_hover_text(&voice.description);
                                                }
                                                if resp.clicked() {
                                                    state.draft.tts_voice = voice.id.clone();
                                                    state.dirty = true;
                                                }
                                            }
                                        })
                                        .response
                                        .with_action_cursor();
                                }
                            });
                        });
                        ui.end_row();

                        ui.label(RichText::new("Tốc độ đọc (Speed)").color(theme::TEXT_SECONDARY));
                        ui.horizontal_wrapped(|ui| {
                            if ui
                                .add(
                                    egui::Slider::new(&mut state.draft.tts_speed, 0.5..=2.0)
                                        .step_by(0.05)
                                        .suffix("x"),
                                )
                                .with_action_cursor()
                                .changed()
                            {
                                state.dirty = true;
                            }
                            ui.label(
                                RichText::new("(Mặc định 1.0x)")
                                    .size(11.5)
                                    .color(theme::TEXT_MUTED),
                            );
                        });
                        ui.end_row();

                        ui.label(
                            RichText::new("Chế độ chạy thử (Dry Run)").color(theme::TEXT_SECONDARY),
                        );
                        if ui
                            .checkbox(
                                &mut state.draft.dry_run,
                                "Bật Dry Run mặc định (tạo kịch bản & video nhưng không upload thật lên YouTube)",
                            )
                            .with_action_cursor()
                            .changed()
                        {
                            state.dirty = true;
                        }
                        ui.end_row();
                    });

                ui.add_space(10.0);
                egui::Frame::new()
                    .fill(theme::ACCENT_SKY.gamma_multiply(0.10))
                    .stroke(Stroke::new(1.0_f32, theme::ACCENT_SKY.gamma_multiply(0.35)))
                    .corner_radius(CornerRadius::same(7))
                    .inner_margin(Margin::symmetric(10, 8))
                    .show(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(
                                    RichText::new(egui_phosphor::regular::WAVEFORM)
                                        .color(theme::ACCENT_SKY),
                                );
                                ui.label(
                                    RichText::new(
                                        "CIT Voice Studio (offline TTS tiếng Việt 48 kHz) đã được nhúng chạy ngầm tự động tại",
                                    )
                                    .size(12.0)
                                    .color(theme::TEXT_SECONDARY),
                                );
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(DEFAULT_CIT_VOICE_URL)
                                            .monospace()
                                            .strong()
                                            .size(12.0)
                                            .color(theme::ACCENT_SKY),
                                    )
                                    .selectable(true),
                                );
                                ui.label(
                                    RichText::new(
                                        "— không cần bật ứng dụng ngoài, tự khởi chạy khi cần và tự tắt sạch khi thoát.",
                                    )
                                    .size(12.0)
                                    .color(theme::TEXT_SECONDARY),
                                );
                            });
                            if !state.cit_engine_summary.is_empty() {
                                ui.add_space(4.0);
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&state.cit_engine_summary)
                                            .size(11.5)
                                            .color(theme::ACCENT_EMERALD),
                                    )
                                    .wrap(),
                                );
                            }
                        });
                    });
            });

            ui.add_space(12.0);

            // Card 4: RedisMQ Scheduler & Background System Tray
            theme::card_frame().show(ui, |ui| {
                theme::horizontal_split_row(
                    ui,
                    |ui| {
                        if state.draft.redis_enabled {
                            theme::status_pill(ui, "RedisMQ: Bật", theme::ACCENT_EMERALD);
                        } else {
                            theme::status_pill(ui, "RedisMQ: Tắt", theme::TEXT_MUTED);
                        }
                    },
                    |ui| {
                        ui.add(
                            egui::Label::new(
                                RichText::new(format!(
                                    "{} RedisMQ & Chạy ngầm (System Tray)",
                                    egui_phosphor::regular::DATABASE
                                ))
                                .size(16.0)
                                .strong()
                                .color(theme::ACCENT_SKY),
                            )
                            .truncate(),
                        );
                    },
                );
                ui.add_space(10.0);

                egui::Grid::new("redis_settings_grid")
                    .num_columns(2)
                    .spacing([14.0, 10.0])
                    .min_col_width(175.0)
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new("Bật lịch RedisMQ").color(theme::TEXT_SECONDARY),
                        );
                        if ui
                            .checkbox(
                                &mut state.draft.redis_enabled,
                                "Dùng RedisMQ (ZSET + Streams + Pub/Sub) để lập lịch không tốn CPU",
                            )
                            .with_action_cursor()
                            .changed()
                        {
                            state.dirty = true;
                        }
                        ui.end_row();

                        ui.label(RichText::new("Redis URL").color(theme::TEXT_SECONDARY));
                        let redis_url_w = ui.available_width().clamp(160.0, 380.0);
                        if ui
                            .add(
                                egui::TextEdit::singleline(&mut state.draft.redis_url)
                                    .hint_text("redis://127.0.0.1:6379")
                                    .desired_width(redis_url_w),
                            )
                            .with_text_cursor()
                            .changed()
                        {
                            state.dirty = true;
                        }
                        ui.end_row();

                        ui.label(RichText::new("Redis Password").color(theme::TEXT_SECONDARY));
                        ui.horizontal(|ui| {
                            let pass_w = (ui.available_width() - 48.0).clamp(160.0, 380.0);
                            let resp = ui
                                .add(
                                    egui::TextEdit::singleline(&mut state.draft.redis_password)
                                        .password(!state.show_redis_password)
                                        .hint_text("Để trống nếu Redis không yêu cầu mật khẩu")
                                        .desired_width(pass_w),
                                )
                                .with_text_cursor();
                            if resp.changed() {
                                state.dirty = true;
                            }
                            let eye_icon = if state.show_redis_password {
                                egui_phosphor::regular::EYE_SLASH
                            } else {
                                egui_phosphor::regular::EYE
                            };
                            if ui
                                .add(theme::secondary_button(eye_icon))
                                .with_action_cursor()
                                .on_hover_text("Hiện / Ẩn mật khẩu Redis")
                                .clicked()
                            {
                                state.show_redis_password = !state.show_redis_password;
                            }
                        });
                        ui.end_row();

                        ui.label(
                            RichText::new("Thu xuống System Tray").color(theme::TEXT_SECONDARY),
                        );
                        if ui
                            .checkbox(
                                &mut state.draft.minimize_to_tray,
                                "Tự động thu gọn xuống System Tray (0% CPU/GPU UI) khi đóng cửa sổ lúc Automation đang chạy",
                            )
                            .with_action_cursor()
                            .changed()
                        {
                            state.dirty = true;
                        }
                        ui.end_row();
                    });

                ui.add_space(10.0);
                ui.horizontal_wrapped(|ui| {
                    let testing_redis = pending_actions.contains(&PendingAction::TestRedis);
                    if theme::loading_button(
                        ui,
                        !is_busy && !state.draft.redis_url.trim().is_empty(),
                        testing_redis,
                        format!(
                            "{} Kiểm tra kết nối Redis",
                            egui_phosphor::regular::PLUGS_CONNECTED
                        ),
                        "Đang kiểm tra Redis...",
                        ActionButtonKind::Secondary,
                    )
                    .on_hover_text("Kết nối thử tới Redis và chạy lệnh PING")
                    .clicked()
                    {
                        actions.push(SettingsAction::Command(
                            EngineCommand::TestRedisConnection {
                                url: state.draft.redis_url.clone(),
                                password: state.draft.redis_password.clone(),
                            },
                        ));
                    }
                    ui.add(
                        egui::Label::new(
                            RichText::new(
                                "Nếu Redis chưa chạy hoặc mất kết nối, hệ thống sẽ tự động dự phòng về bộ ngủ tĩnh nội bộ.",
                            )
                            .size(11.5)
                            .color(theme::TEXT_MUTED),
                        )
                        .wrap(),
                    );
                });
            });

            ui.add_space(14.0);

            // =================================================================
            // CARD 5: TikTok Login Kit & Content Posting API (OAuth PKCE)
            // =================================================================
            theme::card_frame().show(ui, |ui| {
                let tt_connected = state.draft.has_tiktok_oauth();
                theme::horizontal_split_row(
                    ui,
                    |ui| {
                        let (badge_text, badge_color) = if tt_connected {
                            let label = if state.draft.tiktok_display_name.trim().is_empty() {
                                "Đã kết nối TikTok".to_string()
                            } else {
                                format!("TikTok: {}", state.draft.tiktok_display_name)
                            };
                            (label, theme::ACCENT_EMERALD)
                        } else {
                            ("Chưa kết nối TikTok".to_string(), theme::TEXT_MUTED)
                        };
                        theme::status_pill(ui, &badge_text, badge_color);
                    },
                    |ui| {
                        ui.label(
                            RichText::new(format!(
                                "{} TikTok Login Kit & Content Posting API",
                                egui_phosphor::fill::TIKTOK_LOGO
                            ))
                            .size(15.5)
                            .strong()
                            .color(theme::TEXT_PRIMARY),
                        );
                    },
                );

                ui.add_space(4.0);
                ui.add(
                    egui::Label::new(
                        RichText::new(format!(
                            "Desktop Redirect URI: {}  |  Scopes: user.info.basic, video.publish, video.upload",
                            crate::services::tiktok::TIKTOK_OAUTH_REDIRECT_URI
                        ))
                        .size(11.5)
                        .color(theme::TEXT_SECONDARY),
                    )
                    .selectable(true)
                    .wrap(),
                );
                ui.add_space(8.0);

                egui::Grid::new("settings_tiktok_grid")
                    .num_columns(2)
                    .spacing([14.0, 10.0])
                    .show(ui, |ui| {
                        ui.label(RichText::new("TikTok Client Key").color(theme::TEXT_SECONDARY));
                        let key_w = (ui.available_width() - 12.0).clamp(180.0, 420.0);
                        if ui
                            .add(
                                egui::TextEdit::singleline(&mut state.draft.tiktok_client_key)
                                    .hint_text("Nhập Client Key từ TikTok Sandbox / Production")
                                    .desired_width(key_w),
                            )
                            .with_text_cursor()
                            .changed()
                        {
                            state.dirty = true;
                        }
                        ui.end_row();

                        ui.label(
                            RichText::new("TikTok Client Secret").color(theme::TEXT_SECONDARY),
                        );
                        ui.horizontal(|ui| {
                            let sec_w = (ui.available_width() - 48.0).clamp(160.0, 380.0);
                            if ui
                                .add(
                                    egui::TextEdit::singleline(
                                        &mut state.draft.tiktok_client_secret,
                                    )
                                    .password(!state.show_tiktok_client_secret)
                                    .hint_text("Nhập Client Secret (được che mặc định)")
                                    .desired_width(sec_w),
                                )
                                .with_text_cursor()
                                .changed()
                            {
                                state.dirty = true;
                            }
                            let eye_icon = if state.show_tiktok_client_secret {
                                egui_phosphor::regular::EYE_SLASH
                            } else {
                                egui_phosphor::regular::EYE
                            };
                            if ui
                                .add(theme::secondary_button(eye_icon))
                                .with_action_cursor()
                                .on_hover_text("Hiện / Ẩn TikTok Client Secret")
                                .clicked()
                            {
                                state.show_tiktok_client_secret = !state.show_tiktok_client_secret;
                            }
                        });
                        ui.end_row();

                        ui.label(
                            RichText::new("Tự động gửi TikTok").color(theme::TEXT_SECONDARY),
                        );
                        if ui
                            .checkbox(
                                &mut state.draft.tiktok_auto_publish,
                                "Tự động gửi bản nháp Inbox lên TikTok song song khi Automation đăng YouTube",
                            )
                            .with_action_cursor()
                            .changed()
                        {
                            state.dirty = true;
                        }
                        ui.end_row();
                    });

                ui.add_space(10.0);
                ui.horizontal_wrapped(|ui| {
                    let tt_connecting = pending_actions.contains(&PendingAction::TikTokOAuth);
                    let can_connect = !is_busy && state.draft.has_tiktok_credentials();
                    if theme::loading_button(
                        ui,
                        can_connect,
                        tt_connecting,
                        format!(
                            "{} Connect TikTok",
                            egui_phosphor::regular::SIGN_IN
                        ),
                        "Đang chờ đăng nhập TikTok...",
                        ActionButtonKind::Primary,
                    )
                    .on_hover_text(
                        "Lưu Client Key/Secret và mở trình duyệt đăng nhập TikTok OAuth PKCE",
                    )
                    .clicked()
                    {
                        actions.push(SettingsAction::Command(EngineCommand::UpdateSettings(
                            state.draft.clone(),
                        )));
                        state.dirty = false;
                        actions.push(SettingsAction::Command(EngineCommand::StartTikTokOAuth));
                    }

                    if tt_connected
                        && ui
                            .add_enabled(
                                !is_busy,
                                theme::danger_button(format!(
                                    "{} Ngắt kết nối TikTok",
                                    egui_phosphor::regular::SIGN_OUT
                                )),
                            )
                            .with_action_cursor()
                            .clicked()
                    {
                        state.draft.tiktok_access_token.clear();
                        state.draft.tiktok_refresh_token.clear();
                        state.draft.tiktok_open_id.clear();
                        state.draft.tiktok_display_name.clear();
                        state.draft.tiktok_avatar_url.clear();
                        state.dirty = true;
                        actions.push(SettingsAction::Command(EngineCommand::UpdateSettings(
                            state.draft.clone(),
                        )));
                    }
                });
            });

            ui.add_space(14.0);

            // Bottom Save Bar
            ui.horizontal(|ui| {
                if ui
                    .add(theme::success_button(format!(
                        "{} Lưu tất cả cài đặt",
                        egui_phosphor::regular::CHECK
                    )))
                    .with_action_cursor()
                    .clicked()
                {
                    actions.push(SettingsAction::Command(EngineCommand::UpdateSettings(
                        state.draft.clone(),
                    )));
                    state.dirty = false;
                }
            });
            ui.add_space(12.0);
        });

    actions
}
