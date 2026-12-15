---
trigger: always_on
description: Enforces egui-phosphor icon usage, Vietnamese font and icon fallback invariants, Dark Studio theme tokens, collapsible Live Log panel, and DashboardStats-driven charts.
---

# Rust `eframe` / `egui` UI Rules

## 1. Icons — Phosphor Only
- Always use `egui-phosphor` icons (`egui_phosphor::regular::*` or `egui_phosphor::fill::*`) for UI chrome, navigation, buttons, status dots, and log levels.
- **NEVER** use raw Unicode emoji fallbacks (e.g. `🚀`, `⚙️`, `✅`) for UI chrome.

## 2. Vietnamese Font & Icon Registration Invariant (`src/ui/theme.rs`)
- In `theme::configure_fonts(ctx)`:
  - Keep Windows Vietnamese-capable TTF loading (`segoeui.ttf` fallback chain for `FontFamily::Proportional`, `consola.ttf` fallback chain for `FontFamily::Monospace`).
  - Call `egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Regular)` **ONCE** (calling it twice or overwriting font families breaks icon glyph lookup).
  - Keep `"phosphor"` registered in **BOTH** `FontFamily::Proportional` and `FontFamily::Monospace` so Phosphor icons inside `.monospace()` labels (such as `src/ui/log_panel.rs`) render without missing-glyph boxes.

## 3. Layout & Mandatory Material UI (MUI) Dark Mode Theme (Single Theme Only)
- Preserve the 3-pane layout in `src/app.rs`: left `nav_sidebar`, central workspace (`CentralPanel`), and collapsible right-side Live Log panel (`src/ui/log_panel.rs`, collapsed to a slim right-edge rail by default with 1-click expand/collapse, also toggleable from the sidebar).
- **Dark Mode Only (Material UI Dark Mode Palette):** The UI has a single mandatory dark theme configured centrally in `src/app_settings.rs` (`MUI_DARK`, `WINDOW_CONFIG`, `LAYOUT_CONFIG`) and re-exported through `src/ui/theme.rs`. **NEVER** add a light mode, theme switcher, or ad-hoc hardcoded colors outside `src/app_settings.rs`.
- **Anti-Light-Mode / Anti-White-Input Invariant (`src/ui/theme.rs`):** In `theme::apply_theme(ctx)`, ALWAYS force `ctx.set_theme(egui::Theme::Dark)`, set `opts.theme_preference = egui::ThemePreference::Dark`, and apply the dark `Visuals` (with dark `extreme_bg_color = MUI_DARK.input_bg` and dark `widgets.inactive.bg_fill = MUI_DARK.surface_dp4`) to **BOTH** `egui::Theme::Dark` and `egui::Theme::Light` via `ctx.set_visuals_of(...)` so Windows OS Light Mode can never produce white `TextEdit`, `ComboBox`, or `Checkbox` controls.
- **Official Material UI (MUI) Dark Tokens (`src/app_settings.rs` -> `src/ui/theme.rs`):**
  - **Backgrounds & Elevation:** `background.default` `#121212` (`BG_DARK`), panel `#181818` (`BG_PANEL`), `background.paper` `#1E1E1E` (`BG_CARD`), elevated 4dp `#272727` (`BG_CARD_ELEVATED`), input well `#1B1B1B` (`BG_INPUT`), `divider` `#2E2E2E` (`BORDER`), input border `#383838` (`BORDER_INPUT`).
  - **Text:** `text.primary` `#FFFFFF` (`TEXT_PRIMARY`), `text.secondary` `#B3B3B3` (`TEXT_SECONDARY`), `text.disabled` `#757575` (`TEXT_MUTED`), dark ink on light accents `#0D1B2A` (`TEXT_ON_ACCENT`).
  - **Accents & Semantics:** Primary `#90CAF9` (`ACCENT_PRIMARY` / `ACCENT_INDIGO`), Secondary `#CE93D8` (`ACCENT_PURPLE`), Success `#66BB6A` (`ACCENT_EMERALD`), Warning `#FFA726` (`ACCENT_AMBER`), Error `#F44336` (`ACCENT_YOUTUBE`) / `#E57373` (`ACCENT_ROSE`), Info `#29B6F6` (`ACCENT_SKY`).
- Reuse tokens and helpers from `src/ui/theme.rs` (`card_frame()`, `accent_card_frame()`, `primary_button()`, `success_button()`, `danger_button()`, `secondary_button()`, `status_pill()`).

## 4. Responsive Dashboard Charts (`src/ui/dashboard.rs`)
- Keep all KPI cards and custom `egui::Painter` charts responsive to available panel width (`ui.available_width()`, `ui.columns(...)`) and strictly driven by `DashboardStats` (`SeriesPlan::stats()` / `DashboardStats::from_plans()`).

## 5. Standard Action Cursors
- Keep `visuals.interact_cursor = Some(egui::CursorIcon::PointingHand)` and `style.interaction.selectable_labels = false` in `theme::apply_theme` (`src/ui/theme.rs`) so static UI labels keep `CursorIcon::Default` instead of showing an I-beam text cursor.
- Chain `theme::ResponseCursorExt::with_action_cursor()` on interactive controls (buttons, checkboxes, ComboBoxes, selectable items, hyperlinks, and custom `Sense::click()` regions) so enabled controls show `CursorIcon::PointingHand` and disabled controls (`add_enabled(false, ...)`) show `CursorIcon::NotAllowed`.
- Chain `theme::ResponseCursorExt::with_text_cursor()` on `TextEdit` inputs (and use `.selectable(true)` only on intentionally copyable labels such as Redirect URIs, file paths, errors, and log lines).
- Preserve standard `ResizeHorizontal` cursors on resizable panels (e.g. `live_log_panel`).
