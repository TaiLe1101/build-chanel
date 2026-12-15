---
trigger: always_on
description: Enforces UI/engine thread separation, disk-to-engine storage sync invariants, structured logging/progress reporting, and zero-warning verification gates.
---

# Architecture & Boundaries

## 1. Strict UI vs. Engine Separation
- `src/ui/*` and `src/app.rs` run on the `eframe` UI thread and **MUST NEVER** perform blocking network calls, FFmpeg/PowerShell subprocess execution, or long-running loops.
- All async or heavy work MUST be triggered by sending an `EngineCommand` via `EngineHandle::cmd_tx` (`src/models.rs`) to the background Tokio runtime in `src/services/engine.rs`.
- Results, state updates, and logs MUST flow back through `EngineEvent` on `internal_tx` -> `ui_event_tx`, where `spawn_engine` automatically calls `ctx.request_repaint()` so the UI updates in real time.

## 2. Storage Sync Invariant (SQLite `data/auto_youtube.db`)
- All application state (`app_settings`, `series_plans`, `episodes`, `gemini_models`, `app_meta`, `ai_skills`) is persisted in SQLite (`data/auto_youtube.db`, WAL mode, `foreign_keys = ON`) via `Storage` (`src/storage.rs`), with one-time automatic migration from legacy JSON files if present.
- The UI (e.g., `PlannerAction::SaveEpisode` and `PlannerAction::DeletePlan` in `src/app.rs`) writes user edits directly to SQLite via `Storage`.
- Therefore, `src/services/engine.rs` **MUST** call `SharedState::reload_plans_from_storage()` before reading, mutating, or executing plans (`handle_generate_plan`, `handle_automation_loop`, `execute_episode_pipeline`) so UI-side edits are never clobbered by stale in-memory state.

## 3. Just-in-Time Daily Scheduling Invariant
- Automated series execution (`handle_automation_loop`) **MUST** evaluate `select_next_due_episode(plan, today)` before generating scripts or rendering videos.
- Never pre-generate scripts or videos for future episodes (`scheduled_date > today`) or exceed `plan.request.episodes_per_day.max(1)` published episodes per day during automation, to conserve AI API tokens. When no episode is due today, wait cleanly in cancellable 1-second increments (`WaitingForSchedule`) while respecting `PauseAutomation`.
- Manual single-episode execution (`EngineCommand::RunSingleEpisode`) remains immediate when explicitly triggered by the user.

## 4. Pipeline Transparency & State Persistence
- Every stage transition in `execute_episode_pipeline` (`GeneratingScript` -> `GeneratingAudio` -> `RenderingVideo` -> `Uploading` -> `Published` / `Failed`) MUST:
  1. Emit structured `AppLogger` entries (`step`, `info`, `success`, `warn`, or `error`) with a clear stage name (e.g. `"Engine"`, `"Gemini"`, `"Video/TTS"`, `"Video/Render"`, `"YouTube/Upload"`).
  2. Emit `EngineEvent::ProgressUpdated(PipelineProgress)` via `emit_progress(...)`.
  3. Persist `SeriesPlan` to disk and notify the UI via `update_and_persist_episode(...)` (sending `EngineEvent::PlanUpdated`).
- Respect `cancel_flag` between stages and revert interrupted episodes cleanly via `revert_paused_episode(...)`.

## 5. Verification Gate
- Every Rust code change MUST pass both `cargo check` and `cargo test` with **0 errors and 0 warnings** before completion.
- Add or update unit tests whenever modifying JSON parsers, FFmpeg filter/arg builders, WAV header parsing, OAuth/upload payload builders, or `DashboardStats` aggregation.
