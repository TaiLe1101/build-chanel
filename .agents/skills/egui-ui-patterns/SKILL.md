---
name: egui-ui-patterns
description: >-
  Step-by-step runbook for building and extending eframe/egui UI components in Auto YouTube Studio,
  including adding NavTab screens, Dark Studio cards, custom egui::Painter charts, egui-phosphor
  icons, and EngineCommand/EngineEvent wiring. Use when modifying or adding UI views in src/ui/*
  or src/app.rs.
---

# eframe / egui UI Patterns Runbook

## Architecture Recap
- `src/app.rs` owns `AutoYouTubeApp`, `NavTab`, left `nav_sidebar`, right `live_log_panel`, central workspace, and `poll_engine_events()`.
- `src/ui/*` modules are pure immediate-mode renderers that take `&mut <View>State` + read-only snapshots (`&[SeriesPlan]`, `&PipelineProgress`, `&LogBuffer`) and return typed actions (`Option<DashboardAction>`, `Vec<PlannerAction>`, `Vec<EngineCommand>`).
- Never execute HTTP calls, FFmpeg, or blocking disk loops inside `src/ui/*`.

## 1. Adding a New Tab (`NavTab`)
1. Create `src/ui/<feature>.rs` with:
   - `pub struct <Feature>State` (deriving `Default` or providing `::new(...)`).
   - `pub enum <Feature>Action` (or return `Vec<EngineCommand>` directly like `src/ui/settings.rs`).
   - `pub fn render_<feature>(ui: &mut egui::Ui, state: &mut <Feature>State, ...) -> Vec<<Feature>Action>`.
2. Export `pub mod <feature>;` in `src/ui/mod.rs`.
3. In `src/app.rs`:
   - Add a variant to `NavTab`.
   - Store `<feature>_state: <Feature>State` on `AutoYouTubeApp` and initialize it in `AutoYouTubeApp::new`.
   - Register a sidebar entry in `render_sidebar()` via `self.nav_item(ui, NavTab::<Feature>, egui_phosphor::regular::<ICON>, "<Title>", "<Subtitle>")`.
   - Match `NavTab::<Feature>` inside `CentralPanel` in `eframe::App::update` and dispatch returned actions via `self.send_command(...)`.

## 2. Styling with Material UI (MUI) Dark Mode Tokens (`src/app_settings.rs` & `src/ui/theme.rs`)
- **Single Theme Only (MUI Dark Mode):** All colors and layout metrics live centrally in `src/app_settings.rs` (`MUI_DARK`, `WINDOW_CONFIG`, `LAYOUT_CONFIG`) and are re-exported by `src/ui/theme.rs`. Never introduce light mode or hardcoded hex/RGB colors outside `src/app_settings.rs`.
- **Prevent White Inputs on OS Light Mode:** `theme::apply_theme(ctx)` forces `egui::Theme::Dark`, `ThemePreference::Dark`, and applies dark `Visuals` (`extreme_bg_color = MUI_DARK.input_bg`, `widgets.inactive.bg_fill = MUI_DARK.surface_dp4`) to both `Theme::Dark` and `Theme::Light`. Never override `TextEdit::background_color(...)` with light colors.
- **Core MUI Dark Palette:**
  - Backgrounds: `#121212` (`BG_DARK`), `#181818` (`BG_PANEL`), `#1E1E1E` (`BG_CARD`), `#272727` (`BG_CARD_ELEVATED`), `#1B1B1B` (`BG_INPUT`)
  - Borders: `#2E2E2E` (`BORDER`), `#383838` (`BORDER_INPUT`), `#90CAF9` (`BORDER_ACTIVE`)
  - Text: `#FFFFFF` (`TEXT_PRIMARY`), `#B3B3B3` (`TEXT_SECONDARY`), `#757575` (`TEXT_MUTED`), `#0D1B2A` (`TEXT_ON_ACCENT`)
  - Accents: Primary `#90CAF9` (`ACCENT_PRIMARY` / `ACCENT_INDIGO`), Secondary `#CE93D8` (`ACCENT_PURPLE`), Success `#66BB6A` (`ACCENT_EMERALD`), Warning `#FFA726` (`ACCENT_AMBER`), Error `#F44336` (`ACCENT_YOUTUBE`) / `#E57373` (`ACCENT_ROSE`), Info `#29B6F6` (`ACCENT_SKY`)
- **Cards:** Wrap sections in `theme::card_frame().show(ui, |ui| { ... })` or `theme::accent_card_frame(accent).show(...)`.
- **Buttons:** Use `theme::primary_button(...)`, `theme::success_button(...)`, `theme::danger_button(...)`, or `theme::secondary_button(...)`.
- **Badges:** Use `theme::status_pill(ui, label, color)`.
- **Icons:** Prefix labels/buttons with `egui_phosphor::regular::*` or `egui_phosphor::fill::*` (e.g. `format!("{} Lưu cài đặt", egui_phosphor::regular::FLOPPY_DISK)`). Never use raw emojis.
- **Fonts:** Do not alter `theme::configure_fonts` unless preserving Vietnamese TTF loading (`segoeui.ttf` / `consola.ttf`), single `egui_phosphor::add_to_fonts(..., Variant::Regular)` call, and `"phosphor"` in both `FontFamily::Proportional` and `FontFamily::Monospace`.

## 3. Drawing Custom `egui::Painter` Charts (`src/ui/dashboard.rs`)
1. Drive all metrics from `DashboardStats` (`SeriesPlan::stats()` or `DashboardStats::from_plans(plans)`).
2. Allocate responsive space with `let (rect, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());`.
3. Draw using `let painter = ui.painter_at(rect);` with `StrokeKind::Inside` / `CornerRadius` (egui 0.31 API) and `theme::*` colors.
4. Show hover tooltips via `response.hover_pos()` hit-testing against painted bar/segment rects.
5. Handle empty states gracefully (`stats.total_episodes == 0` or `stats.daily_uploads.is_empty()`).

## 4. Wiring New Async Actions (`EngineCommand` <-> `EngineEvent`)
1. Add the command variant to `EngineCommand` and (if needed) response variant to `EngineEvent` in `src/models.rs`.
2. Handle the command inside `spawn_engine`'s `while let Some(cmd) = cmd_rx.recv().await` loop in `src/services/engine.rs`:
   - Spawn async work with `tokio::spawn`.
   - Emit logs via `AppLogger` and state updates via `internal_tx.send(EngineEvent::...)` (which automatically calls `repaint_ctx.request_repaint()`).
   - Call `guard.reload_plans_from_storage()` before reading or mutating `guard.plans`.
3. Handle the new `EngineEvent` in `AutoYouTubeApp::poll_engine_events()` (`src/app.rs`).
4. If the operation is busy/animated, ensure `AutomationState::is_busy()` returns `true` so `update()` schedules `ctx.request_repaint_after(Duration::from_millis(100))`.

## 5. Verification
```powershell
cargo check
cargo test
```
Verify 0 errors and 0 warnings, then run `cargo run` to visually check Vietnamese glyphs, Phosphor icons, Live Log panel resizing, and responsive layout.
