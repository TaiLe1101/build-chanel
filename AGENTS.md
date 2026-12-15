# Auto YouTube Studio — Workspace Agent Contract

Desktop application (`auto-youtube-studio`) for automated YouTube channel planning, AI script & slide generation, local FFmpeg video rendering, and YouTube Data API v3 publishing.

## Tech Stack
- **GUI:** Rust (`edition = "2021"`), `eframe` 0.31 / `egui` 0.31, `egui-phosphor` 0.9 (`regular`, `fill`)
- **Async & HTTP:** `tokio` 1 (`full`), `reqwest` 0.12 (`json`, `rustls-tls`), `tiny_http` 0.12 (OAuth2 loopback), `open` 5
- **Data & Errors:** `rusqlite` 0.32 (`bundled` SQLite), `serde`, `serde_json`, `chrono`, `uuid`, `anyhow`, `urlencoding`
- **External Media Tools:** Windows PowerShell SAPI (`System.Speech`) for TTS + `ffmpeg` (720p H.264/AAC MP4)

## Module Ownership
| Path | Responsibility |
| --- | --- |
| `src/main.rs` | `eframe::run_native` entrypoint and window configuration |
| `src/app_settings.rs` | Central Material UI (MUI) Dark Mode palette (`MUI_DARK`), window & layout configuration (`WINDOW_CONFIG`, `LAYOUT_CONFIG`) |
| `src/app.rs` | `AutoYouTubeApp`: `NavTab` routing, sidebar, `EngineEvent` polling, action dispatch |
| `src/models.rs` | Shared domain models (`AppSettings`, `PlanRequest`, `SeriesPlan`, `Episode`, `EpisodeStatus`, `PipelineProgress`, `DashboardStats`, `LogEntry`, `EngineCommand`, `EngineEvent`) |
| `src/storage.rs` | Local SQLite persistence (`Storage` -> `data/auto_youtube.db` with one-time auto-migration from legacy JSON files) |
| `src/logger.rs` | Thread-safe `LogBuffer` ring buffer and `AppLogger` forwarding `EngineEvent::Log` |
| `src/services/engine.rs` | Background Tokio runtime (`spawn_engine`), command loop, Just-in-Time daily episode scheduler (`select_next_due_episode`), 4-stage episode pipeline, cancellation & state persistence |
| `src/services/gemini.rs` | Gemini REST API (`generate_series_plan`, `generate_episode_script`, `test_connection`, `strip_json_fences`, Dry-Run sample script) |
| `src/services/video.rs` | TTS synthesis (`generate_tts_audio`), FFmpeg slide filtergraph (`build_slide_filter_script`), MP4 rendering (`render_video_from_audio`) |
| `src/services/youtube.rs` | Google OAuth2 Desktop loopback (`127.0.0.1:8765`), token refresh, YouTube Data API v3 Resumable Upload (`upload_video`) |
| `src/ui/theme.rs` | Material UI Dark Mode visuals & token bindings (from `src/app_settings.rs`), Vietnamese TTF + Phosphor font registration, reusable frames/buttons/badges |
| `src/ui/dashboard.rs` | KPI cards, `egui::Painter` donut & bar charts driven by `DashboardStats`, upcoming schedule |
| `src/ui/planner.rs` | Series plan creation form, episode table, Content Inspector editor, Automation & Dry-Run controls |
| `src/ui/settings.rs` | Masked API key & OAuth2 configuration, model presets, FFmpeg/TTS/output settings |
| `src/ui/log_panel.rs` | Persistent right-side Live Log panel with level filters, search, auto-scroll, and active step banner |

## Mandatory Verification Gate
Before finishing any code change, run and verify **0 errors and 0 warnings**:
```powershell
cargo check
cargo test
```

## Workspace Rules (Always-On)
- `.agents/rules/architecture-and-boundaries.md` — UI/engine separation, `reload_plans_from_storage()` invariant, structured logging, verification gate
- `.agents/rules/rust-egui-ui.md` — `egui-phosphor` icons, Vietnamese font/icon registration, Live Log panel, Dark Studio theme & Dashboard charts
- `.agents/rules/automation-and-security.md` — Secret hygiene, `.gitignore` boundaries, `dry_run` preservation, UTF-8 temp files for FFmpeg & SAPI

## Project Skills (On-Demand Runbooks)
- `.agents/skills/egui-ui-patterns/SKILL.md` — Adding tabs, cards, `egui::Painter` charts, Phosphor icons, and `EngineCommand`/`EngineEvent` wiring
- `.agents/skills/video-pipeline-ffmpeg/SKILL.md` — Upgrading TTS, slide layouts, subtitles, BGM, and FFmpeg encoding flags
- `.agents/skills/gemini-prompt-tuning/SKILL.md` — Tuning Gemini plan/script schemas, continuation batching, SEO metadata, and parser tests
- `.agents/skills/youtube-oauth-upload/SKILL.md` — Configuring/debugging YouTube OAuth2, token refresh, resumable upload, scheduling, and thumbnails
