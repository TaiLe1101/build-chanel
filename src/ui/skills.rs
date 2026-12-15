use std::collections::HashSet;

use chrono::Local;
use eframe::egui::{self, CornerRadius, Margin, RichText, Stroke};
use uuid::Uuid;

use crate::models::{AiSkill, PendingAction, SkillAspectRatio, SkillScope, SkillStyle};
use crate::ui::theme::{self, ActionButtonKind, ResponseCursorExt};

#[derive(Debug, Clone)]
pub enum SkillsAction {
    SaveSkill(AiSkill),
    DeleteSkill(String),
    ToggleSkill { id: String, enabled: bool },
    ImportFromUrl(String),
    ImportFromLocalFile(String),
}

pub struct SkillsState {
    pub url_input: String,
    pub local_file_input: String,
    pub search_query: String,
    pub selected_skill_id: Option<String>,

    // Editor buffers
    loaded_skill_id: Option<String>,
    is_creating_new: bool,
    edit_id: String,
    edit_name: String,
    edit_description: String,
    edit_content: String,
    edit_scope: SkillScope,
    edit_aspect_ratio: SkillAspectRatio,
    edit_style: SkillStyle,
    edit_enabled: bool,
    edit_source_url: Option<String>,
    edit_updated_at: String,
    edit_dirty: bool,
}

impl Default for SkillsState {
    fn default() -> Self {
        Self {
            url_input: String::new(),
            local_file_input: String::new(),
            search_query: String::new(),
            selected_skill_id: None,
            loaded_skill_id: None,
            is_creating_new: false,
            edit_id: String::new(),
            edit_name: String::new(),
            edit_description: String::new(),
            edit_content: String::new(),
            edit_scope: SkillScope::Both,
            edit_aspect_ratio: SkillAspectRatio::All,
            edit_style: SkillStyle::General,
            edit_enabled: true,
            edit_source_url: None,
            edit_updated_at: String::new(),
            edit_dirty: false,
        }
    }
}

impl SkillsState {
    pub fn new(skills: &[AiSkill]) -> Self {
        let mut state = Self::default();
        if let Some(first) = skills.first() {
            state.select_skill(first);
        }
        state
    }

    pub fn select_skill(&mut self, skill: &AiSkill) {
        self.selected_skill_id = Some(skill.id.clone());
        self.loaded_skill_id = Some(skill.id.clone());
        self.is_creating_new = false;
        self.edit_id = skill.id.clone();
        self.edit_name = skill.name.clone();
        self.edit_description = skill.description.clone();
        self.edit_content = skill.content.clone();
        self.edit_scope = skill.scope;
        self.edit_aspect_ratio = skill.aspect_ratio;
        self.edit_style = skill.style;
        self.edit_enabled = skill.enabled;
        self.edit_source_url = skill.source_url.clone();
        self.edit_updated_at = skill.updated_at.clone();
        self.edit_dirty = false;
    }

    pub fn start_new_skill(&mut self) {
        self.selected_skill_id = None;
        self.loaded_skill_id = None;
        self.is_creating_new = true;
        self.edit_id = Uuid::new_v4().to_string();
        self.edit_name = String::new();
        self.edit_description = String::new();
        self.edit_content = String::new();
        self.edit_scope = SkillScope::Both;
        self.edit_aspect_ratio = SkillAspectRatio::All;
        self.edit_style = SkillStyle::General;
        self.edit_enabled = true;
        self.edit_source_url = None;
        self.edit_updated_at = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
        self.edit_dirty = false;
    }

    pub fn invalidate_editor_cache(&mut self) {
        if !self.edit_dirty {
            self.loaded_skill_id = None;
        }
    }
}

fn scope_badge_color(scope: SkillScope) -> egui::Color32 {
    match scope {
        SkillScope::Both => theme::ACCENT_PURPLE,
        SkillScope::Planning => theme::ACCENT_SKY,
        SkillScope::Scripting => theme::ACCENT_EMERALD,
    }
}

fn is_http_url(src: &str) -> bool {
    src.starts_with("http://") || src.starts_with("https://")
}

pub fn render_skills(
    ui: &mut egui::Ui,
    state: &mut SkillsState,
    skills: &[AiSkill],
    pending_actions: &HashSet<PendingAction>,
) -> Vec<SkillsAction> {
    let mut actions = Vec::new();

    // Validate selected_skill_id when not creating new
    if !state.is_creating_new {
        if let Some(id) = &state.selected_skill_id {
            if !skills.iter().any(|s| &s.id == id) {
                state.selected_skill_id = skills.first().map(|s| s.id.clone());
                state.loaded_skill_id = None;
                state.edit_dirty = false;
            }
        } else if let Some(first) = skills.first() {
            state.selected_skill_id = Some(first.id.clone());
            state.loaded_skill_id = None;
        }
    }

    let enabled_count = skills.iter().filter(|s| s.enabled).count();

    // Header (Row 1: Title + pill right-first, Row 2: wrapped subtitle)
    theme::horizontal_split_row(
        ui,
        |ui| {
            let pill_color = if enabled_count > 0 {
                theme::ACCENT_PURPLE
            } else {
                theme::TEXT_MUTED
            };
            theme::status_pill(
                ui,
                &format!("Đang bật: {enabled_count}/{}", skills.len()),
                pill_color,
            );
        },
        |ui| {
            ui.add(
                egui::Label::new(
                    RichText::new(format!(
                        "{} Kho AI Skills",
                        egui_phosphor::regular::SPARKLE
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
                "Nhập các skill từ GitHub (SKILL.md), file Markdown cục bộ hoặc tự viết — hệ thống sẽ tự động nạp vào Gemini khi lập kế hoạch và tạo kịch bản video.",
            )
            .size(12.5)
            .color(theme::TEXT_SECONDARY),
        )
        .wrap(),
    );

    ui.add_space(10.0);

    // Import Bar Card
    theme::accent_card_frame(theme::ACCENT_PURPLE).show(ui, |ui| {
        ui.label(
            RichText::new(format!(
                "{} Nhập AI Skill từ GitHub / URL hoặc File cục bộ",
                egui_phosphor::regular::CLOUD_ARROW_DOWN
            ))
            .size(14.5)
            .strong()
            .color(theme::TEXT_PRIMARY),
        );
        ui.add_space(6.0);

        // Row 1: GitHub / Raw URL import (button allocated right-first so it never clips)
        let mut url_btn_clicked = false;
        let mut url_enter_pressed = false;
        let is_importing_url = pending_actions.contains(&PendingAction::ImportSkill);
        let can_import_url = !is_importing_url && !state.url_input.trim().is_empty();
        theme::horizontal_split_row(
            ui,
            |ui| {
                if theme::loading_button(
                    ui,
                    can_import_url,
                    is_importing_url,
                    format!(
                        "{} Tải từ GitHub/URL",
                        egui_phosphor::regular::CLOUD_ARROW_DOWN
                    ),
                    "Đang tải Skill...",
                    ActionButtonKind::Primary,
                )
                .clicked()
                {
                    url_btn_clicked = true;
                }
            },
            |ui| {
                let url_w = ui.available_width().max(80.0);
                let url_resp = ui
                    .add(
                        egui::TextEdit::singleline(&mut state.url_input)
                            .hint_text("https://github.com/user/repo/blob/main/.../SKILL.md")
                            .desired_width(url_w),
                    )
                    .with_text_cursor();
                if url_resp.lost_focus()
                    && ui.input(|i| i.key_pressed(egui::Key::Enter))
                    && can_import_url
                {
                    url_enter_pressed = true;
                }
            },
        );
        if url_btn_clicked || url_enter_pressed {
            let url = state.url_input.trim().to_string();
            actions.push(SkillsAction::ImportFromUrl(url));
            state.url_input.clear();
        }

        ui.add_space(6.0);

        // Row 2: Local .md file import + New Skill button (responsive: single split row or 2 rows)
        let mut file_btn_clicked = false;
        let mut file_enter_pressed = false;
        let mut trigger_new_skill = false;
        let can_import_file = !state.local_file_input.trim().is_empty();
        if ui.available_width() >= 440.0 {
            theme::horizontal_split_row(
                ui,
                |ui| {
                    if ui
                        .add(theme::secondary_button(format!(
                            "{} Tạo Skill mới",
                            egui_phosphor::regular::PLUS
                        )))
                        .with_action_cursor()
                        .clicked()
                    {
                        trigger_new_skill = true;
                    }
                    if ui
                        .add_enabled(
                            can_import_file,
                            theme::secondary_button(format!(
                                "{} Nạp file .md",
                                egui_phosphor::regular::FILE_ARROW_UP
                            )),
                        )
                        .with_action_cursor()
                        .clicked()
                    {
                        file_btn_clicked = true;
                    }
                },
                |ui| {
                    let path_w = ui.available_width().max(80.0);
                    let path_resp = ui
                        .add(
                            egui::TextEdit::singleline(&mut state.local_file_input)
                                .hint_text("Đường dẫn file .md cục bộ (VD: C:\\skills\\SKILL.md)")
                                .desired_width(path_w),
                        )
                        .with_text_cursor();
                    if path_resp.lost_focus()
                        && ui.input(|i| i.key_pressed(egui::Key::Enter))
                        && can_import_file
                    {
                        file_enter_pressed = true;
                    }
                },
            );
        } else {
            let path_resp = ui
                .add(
                    egui::TextEdit::singleline(&mut state.local_file_input)
                        .hint_text("Đường dẫn file .md cục bộ (VD: C:\\skills\\SKILL.md)")
                        .desired_width(ui.available_width()),
                )
                .with_text_cursor();
            if path_resp.lost_focus()
                && ui.input(|i| i.key_pressed(egui::Key::Enter))
                && can_import_file
            {
                file_enter_pressed = true;
            }
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(
                        can_import_file,
                        theme::secondary_button(format!(
                            "{} Nạp file .md",
                            egui_phosphor::regular::FILE_ARROW_UP
                        )),
                    )
                    .with_action_cursor()
                    .clicked()
                {
                    file_btn_clicked = true;
                }
                if ui
                    .add(theme::secondary_button(format!(
                        "{} Tạo Skill mới",
                        egui_phosphor::regular::PLUS
                    )))
                    .with_action_cursor()
                    .clicked()
                {
                    trigger_new_skill = true;
                }
            });
        }
        if file_btn_clicked || file_enter_pressed {
            let path = state.local_file_input.trim().to_string();
            actions.push(SkillsAction::ImportFromLocalFile(path));
            state.local_file_input.clear();
        }
        if trigger_new_skill {
            state.start_new_skill();
        }
    });

    ui.add_space(10.0);

    // Split View: Left Skill List + Right Editor Card
    let avail = ui.available_size();
    let list_width = (avail.x * 0.38).clamp(270.0, 440.0);
    let editor_width = (avail.x - list_width - 10.0).max(300.0);
    let split_height = avail.y.max(360.0);

    ui.horizontal_top(|ui| {
        // Left: Skill List
        ui.allocate_ui_with_layout(
            egui::vec2(list_width, split_height),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                theme::card_frame().show(ui, |ui| {
                    ui.set_min_height(split_height - 4.0);
                    let search_w = (ui.available_width() * 0.42).clamp(80.0, 130.0);
                    theme::horizontal_split_row(
                        ui,
                        |ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut state.search_query)
                                    .hint_text("Tìm skill...")
                                    .desired_width(search_w),
                            )
                            .with_text_cursor();
                        },
                        |ui| {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(format!(
                                        "{} Danh sách Skills ({})",
                                        egui_phosphor::regular::BOOK_OPEN,
                                        skills.len()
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

                    if skills.is_empty() {
                        ui.add_space(24.0);
                        ui.vertical_centered(|ui| {
                            ui.label(
                                RichText::new(egui_phosphor::regular::SPARKLE)
                                    .size(30.0)
                                    .color(theme::TEXT_MUTED),
                            );
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new("Chưa có AI Skill nào")
                                    .size(13.5)
                                    .strong()
                                    .color(theme::TEXT_SECONDARY),
                            );
                            ui.add(
                                egui::Label::new(
                                    RichText::new(
                                        "Dán link GitHub SKILL.md ở trên hoặc nhấn \"Tạo Skill mới\" để bắt đầu.",
                                    )
                                    .size(11.5)
                                    .color(theme::TEXT_MUTED),
                                )
                                .wrap(),
                            );
                        });
                        return;
                    }

                    let q = state.search_query.trim().to_lowercase();
                    egui::ScrollArea::vertical()
                        .id_salt("skills_list_scroll")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            for skill in skills {
                                if !q.is_empty()
                                    && !skill.name.to_lowercase().contains(&q)
                                    && !skill.description.to_lowercase().contains(&q)
                                {
                                    continue;
                                }

                                let is_selected = !state.is_creating_new
                                    && state.selected_skill_id.as_deref()
                                        == Some(skill.id.as_str());
                                let bg = if is_selected {
                                    theme::ACCENT_PURPLE.gamma_multiply(0.20)
                                } else {
                                    theme::BG_CARD_ELEVATED
                                };
                                let border = if is_selected {
                                    theme::ACCENT_PURPLE
                                } else {
                                    theme::BORDER
                                };

                                let mut toggle_clicked = false;
                                let mut enabled_val = skill.enabled;

                                let resp = egui::Frame::new()
                                    .fill(bg)
                                    .stroke(Stroke::new(1.0_f32, border))
                                    .corner_radius(CornerRadius::same(7))
                                    .inner_margin(Margin::symmetric(10, 8))
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        ui.horizontal(|ui| {
                                            if ui
                                                .checkbox(&mut enabled_val, "")
                                                .with_action_cursor()
                                                .on_hover_text("Bật / tắt áp dụng Skill này cho Gemini")
                                                .changed()
                                            {
                                                toggle_clicked = true;
                                            }

                                            let src_icon = match skill.source_url.as_deref() {
                                                Some(u) if is_http_url(u) => {
                                                    egui_phosphor::regular::GLOBE
                                                }
                                                _ => egui_phosphor::regular::FILE_TEXT,
                                            };
                                            let src_color = match skill.source_url.as_deref() {
                                                Some(u) if is_http_url(u) => theme::ACCENT_SKY,
                                                _ => theme::TEXT_SECONDARY,
                                            };
                                            ui.label(
                                                RichText::new(src_icon).size(14.0).color(src_color),
                                            );

                                            let name_color = if skill.enabled {
                                                theme::TEXT_PRIMARY
                                            } else {
                                                theme::TEXT_MUTED
                                            };
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(&skill.name)
                                                        .strong()
                                                        .size(13.0)
                                                        .color(name_color),
                                                )
                                                .truncate(),
                                            );
                                        });

                                        if !skill.description.trim().is_empty() {
                                            ui.add_space(2.0);
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(&skill.description)
                                                        .size(11.5)
                                                        .color(theme::TEXT_SECONDARY),
                                                )
                                                .truncate(),
                                            );
                                        }

                                        ui.add_space(4.0);
                                        theme::horizontal_split_row(
                                            ui,
                                            |ui| {
                                                let status_text = if skill.enabled {
                                                    "Đang bật"
                                                } else {
                                                    "Đã tắt"
                                                };
                                                let status_color = if skill.enabled {
                                                    theme::ACCENT_EMERALD
                                                } else {
                                                    theme::TEXT_MUTED
                                                };
                                                ui.label(
                                                    RichText::new(status_text)
                                                        .size(11.0)
                                                        .color(status_color),
                                                );
                                            },
                                            |ui| {
                                                ui.horizontal_wrapped(|ui| {
                                                    theme::status_pill(
                                                        ui,
                                                        skill.aspect_ratio.short_label(),
                                                        match skill.aspect_ratio {
                                                            SkillAspectRatio::Landscape16x9 => {
                                                                theme::ACCENT_SKY
                                                            }
                                                            SkillAspectRatio::Portrait9x16 => {
                                                                theme::ACCENT_AMBER
                                                            }
                                                            SkillAspectRatio::All => {
                                                                theme::TEXT_SECONDARY
                                                            }
                                                        },
                                                    );
                                                    theme::status_pill(
                                                        ui,
                                                        skill.style.short_label(),
                                                        theme::ACCENT_INDIGO,
                                                    );
                                                    theme::status_pill(
                                                        ui,
                                                        skill.scope.short_label(),
                                                        scope_badge_color(skill.scope),
                                                    );
                                                });
                                            },
                                        );
                                    })
                                    .response
                                    .interact(egui::Sense::click())
                                    .with_action_cursor();

                                if toggle_clicked {
                                    actions.push(SkillsAction::ToggleSkill {
                                        id: skill.id.clone(),
                                        enabled: enabled_val,
                                    });
                                    if state.selected_skill_id.as_deref() == Some(skill.id.as_str())
                                    {
                                        state.edit_enabled = enabled_val;
                                    }
                                } else if resp.clicked() {
                                    state.select_skill(skill);
                                }

                                ui.add_space(5.0);
                            }
                        });
                });
            },
        );

        ui.add_space(6.0);

        // Right: Skill Editor Card
        ui.allocate_ui_with_layout(
            egui::vec2(editor_width, split_height),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                theme::card_frame().show(ui, |ui| {
                    ui.set_min_height(split_height - 4.0);

                    // Sync editor buffer with selected skill when not creating new
                    if !state.is_creating_new {
                        let selected = state
                            .selected_skill_id
                            .as_deref()
                            .and_then(|id| skills.iter().find(|s| s.id == id));

                        let Some(skill) = selected else {
                            ui.centered_and_justified(|ui| {
                                ui.vertical_centered(|ui| {
                                    ui.add_space(40.0);
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(
                                                "Chọn một Skill bên trái để xem/chỉnh sửa hoặc nhấn \"Tạo Skill mới\".",
                                            )
                                            .color(theme::TEXT_MUTED),
                                        )
                                        .wrap(),
                                    );
                                });
                            });
                            return;
                        };

                        if state.loaded_skill_id.as_deref() != Some(skill.id.as_str()) {
                            state.select_skill(skill);
                        }
                    }

                    // Editor Header & Action Buttons (right-first so buttons never collide with title)
                    let header_title = if state.is_creating_new {
                        format!("{} Tạo AI Skill mới", egui_phosphor::regular::PLUS_CIRCLE)
                    } else {
                        format!("{} Chỉnh sửa AI Skill", egui_phosphor::regular::NOTE_PENCIL)
                    };
                    theme::horizontal_split_row(
                        ui,
                        |ui| {
                            if !state.is_creating_new {
                                if ui
                                    .add(theme::danger_button(format!(
                                        "{} Xóa",
                                        egui_phosphor::regular::TRASH
                                    )))
                                    .with_action_cursor()
                                    .clicked()
                                {
                                    actions.push(SkillsAction::DeleteSkill(state.edit_id.clone()));
                                }
                            }

                            let can_save = !state.edit_name.trim().is_empty()
                                && !state.edit_content.trim().is_empty();
                            if ui
                                .add_enabled(
                                    can_save,
                                    theme::success_button(format!(
                                        "{} Lưu Skill",
                                        egui_phosphor::regular::FLOPPY_DISK
                                    )),
                                )
                                .with_action_cursor()
                                .clicked()
                            {
                                let skill = AiSkill {
                                    id: if state.edit_id.trim().is_empty() {
                                        Uuid::new_v4().to_string()
                                    } else {
                                        state.edit_id.clone()
                                    },
                                    name: state.edit_name.trim().to_string(),
                                    description: state.edit_description.trim().to_string(),
                                    content: state.edit_content.clone(),
                                    source_url: state.edit_source_url.clone(),
                                    scope: state.edit_scope,
                                    aspect_ratio: state.edit_aspect_ratio,
                                    style: state.edit_style,
                                    enabled: state.edit_enabled,
                                    updated_at: Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
                                };
                                state.is_creating_new = false;
                                state.edit_dirty = false;
                                state.selected_skill_id = Some(skill.id.clone());
                                state.loaded_skill_id = Some(skill.id.clone());
                                actions.push(SkillsAction::SaveSkill(skill));
                            }
                        },
                        |ui| {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(header_title)
                                        .size(15.0)
                                        .strong()
                                        .color(theme::TEXT_PRIMARY),
                                )
                                .truncate(),
                            );
                        },
                    );

                    ui.add_space(8.0);
                    ui.separator();
                    ui.add_space(8.0);

                    egui::ScrollArea::vertical()
                        .id_salt("skills_editor_scroll")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            let field_w = ui.available_width();

                            egui::Grid::new("skill_editor_meta_grid")
                                .num_columns(2)
                                .spacing([12.0, 8.0])
                                .min_col_width(120.0)
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new("Tên Skill").color(theme::TEXT_SECONDARY),
                                    );
                                    if ui
                                        .add(
                                            egui::TextEdit::singleline(&mut state.edit_name)
                                                .hint_text("VD: YouTube Viral Hooks & Retention")
                                                .desired_width((field_w - 140.0).max(160.0)),
                                        )
                                        .with_text_cursor()
                                        .changed()
                                    {
                                        state.edit_dirty = true;
                                    }
                                    ui.end_row();

                                    ui.label(
                                        RichText::new("Mô tả ngắn").color(theme::TEXT_SECONDARY),
                                    );
                                    if ui
                                        .add(
                                            egui::TextEdit::singleline(&mut state.edit_description)
                                                .hint_text("Tóm tắt ngắn tác dụng của skill này...")
                                                .desired_width((field_w - 140.0).max(160.0)),
                                        )
                                        .with_text_cursor()
                                        .changed()
                                    {
                                        state.edit_dirty = true;
                                    }
                                    ui.end_row();

                                    ui.label(
                                        RichText::new("Phạm vi áp dụng")
                                            .color(theme::TEXT_SECONDARY),
                                    );
                                    ui.horizontal_wrapped(|ui| {
                                        let scope_w = 230.0_f32.min(ui.available_width().max(140.0));
                                        egui::ComboBox::from_id_salt("skill_scope_combo")
                                            .width(scope_w)
                                            .selected_text(state.edit_scope.label())
                                            .show_ui(ui, |ui| {
                                                for &scope in SkillScope::all() {
                                                    if ui
                                                        .selectable_label(
                                                            state.edit_scope == scope,
                                                            scope.label(),
                                                        )
                                                        .with_action_cursor()
                                                        .clicked()
                                                    {
                                                        state.edit_scope = scope;
                                                        state.edit_dirty = true;
                                                    }
                                                }
                                            })
                                            .response
                                            .with_action_cursor();

                                        ui.add_space(10.0);
                                        if ui
                                            .checkbox(&mut state.edit_enabled, "Đang bật")
                                            .with_action_cursor()
                                            .changed()
                                        {
                                            state.edit_dirty = true;
                                        }
                                    });
                                    ui.end_row();

                                    ui.label(
                                        RichText::new("Khung hình Video")
                                            .color(theme::TEXT_SECONDARY),
                                    );
                                    ui.horizontal_wrapped(|ui| {
                                        let ratio_w =
                                            230.0_f32.min(ui.available_width().max(140.0));
                                        egui::ComboBox::from_id_salt("skill_aspect_ratio_combo")
                                            .width(ratio_w)
                                            .selected_text(state.edit_aspect_ratio.label())
                                            .show_ui(ui, |ui| {
                                                for &ratio in SkillAspectRatio::all() {
                                                    if ui
                                                        .selectable_label(
                                                            state.edit_aspect_ratio == ratio,
                                                            ratio.label(),
                                                        )
                                                        .with_action_cursor()
                                                        .clicked()
                                                    {
                                                        state.edit_aspect_ratio = ratio;
                                                        state.edit_dirty = true;
                                                    }
                                                }
                                            })
                                            .response
                                            .with_action_cursor();
                                    });
                                    ui.end_row();

                                    ui.label(
                                        RichText::new("Phong cách (Style)")
                                            .color(theme::TEXT_SECONDARY),
                                    );
                                    ui.horizontal_wrapped(|ui| {
                                        let style_w =
                                            260.0_f32.min(ui.available_width().max(150.0));
                                        egui::ComboBox::from_id_salt("skill_style_combo")
                                            .width(style_w)
                                            .selected_text(state.edit_style.label())
                                            .show_ui(ui, |ui| {
                                                for &st in SkillStyle::all() {
                                                    if ui
                                                        .selectable_label(
                                                            state.edit_style == st,
                                                            st.label(),
                                                        )
                                                        .with_action_cursor()
                                                        .clicked()
                                                    {
                                                        state.edit_style = st;
                                                        state.edit_dirty = true;
                                                    }
                                                }
                                            })
                                            .response
                                            .with_action_cursor();
                                    });
                                    ui.end_row();

                                    if let Some(src) = &state.edit_source_url {
                                        if !src.trim().is_empty() {
                                            ui.label(
                                                RichText::new("Nguồn").color(theme::TEXT_SECONDARY),
                                            );
                                            if is_http_url(src) {
                                                ui.hyperlink_to(
                                                    RichText::new(format!(
                                                        "{} {}",
                                                        egui_phosphor::regular::ARROW_SQUARE_OUT,
                                                        src
                                                    ))
                                                    .size(12.0),
                                                    src,
                                                )
                                                .with_action_cursor();
                                            } else {
                                                ui.add(
                                                    egui::Label::new(
                                                        RichText::new(src)
                                                            .monospace()
                                                            .size(11.5)
                                                            .color(theme::TEXT_SECONDARY),
                                                    )
                                                    .wrap()
                                                    .selectable(true),
                                                );
                                            }
                                            ui.end_row();
                                        }
                                    }
                                });

                            ui.add_space(10.0);
                            ui.label(
                                RichText::new(format!(
                                    "{} Nội dung Skill (Markdown / Prompt hướng dẫn cho Gemini)",
                                    egui_phosphor::regular::CODE
                                ))
                                .size(13.0)
                                .strong()
                                .color(theme::TEXT_PRIMARY),
                            );
                            ui.add_space(4.0);

                            let editor_resp = ui
                                .add(
                                    egui::TextEdit::multiline(&mut state.edit_content)
                                        .font(egui::TextStyle::Monospace)
                                        .desired_rows(16)
                                        .desired_width(ui.available_width())
                                        .hint_text(
                                            "Nhập các quy tắc, cấu trúc kịch bản, tiêu chuẩn SEO, phong cách giọng đọc... bằng Markdown hoặc văn bản thuần.",
                                        ),
                                )
                                .with_text_cursor();
                            if editor_resp.changed() {
                                state.edit_dirty = true;
                            }

                            if !state.edit_updated_at.is_empty() && !state.is_creating_new {
                                ui.add_space(6.0);
                                ui.label(
                                    RichText::new(format!(
                                        "Cập nhật lần cuối: {}",
                                        state.edit_updated_at
                                    ))
                                    .size(11.0)
                                    .color(theme::TEXT_MUTED),
                                );
                            }
                        });
                });
            },
        );
    });

    actions
}
