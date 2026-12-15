---
trigger: always_on
description: Enforces API/OAuth credential hygiene, gitignore boundaries, Dry-Run safety, and UTF-8 temp-file handling for FFmpeg and PowerShell SAPI.
---

# Automation & Security Rules

## 1. Credential & Artifact Hygiene
- **NEVER** hardcode, print, or commit Gemini API keys, YouTube API keys, Google OAuth2 Client Secrets, access tokens, or refresh tokens anywhere in source code, tests, docs, or commits.
- Keep `/target/`, `/data/` (`data/settings.json`, `data/plans.json`), and `/output/` (rendered MP4s and temp folders) excluded in `.gitignore`.
- In `src/ui/settings.rs`, always render secret fields (`gemini_api_key`, `youtube_api_key`, `youtube_client_secret`) masked (`password(true)`) by default with an explicit show/hide toggle.
- **NEVER** pass raw API keys, OAuth tokens, or `Authorization: Bearer ...` headers to `AppLogger` (`LogBuffer` is displayed in the Live Log UI).

## 2. Dry-Run Mode Invariant
- Preserve `dry_run` support end-to-end (`AppSettings::dry_run`, `PlannerState::dry_run`, `EngineCommand::StartAutomation`, `EngineCommand::RunSingleEpisode`, `execute_episode_pipeline`).
- In `dry_run = true`:
  - If `gemini_api_key` is missing, fall back cleanly to `gemini::build_sample_episode_script(...)`.
  - Still run TTS + FFmpeg rendering locally to verify video output end-to-end.
  - Skip real YouTube upload (`youtube::upload_video`) and return simulated IDs (`dryrun-epXX`) so pipeline changes can be tested safely without consuming YouTube Data API upload quota.

## 3. UTF-8 Temp Files for External Processes
- **NEVER** interpolate arbitrary narration text, slide titles, or Vietnamese strings directly into PowerShell commands or FFmpeg `drawtext=text=...` filter strings.
- Always write UTF-8 temporary files inside `video::episode_work_dir(...)`:
  - Pass text to FFmpeg via `textfile=<escaped_path>` using `video::escape_ffmpeg_filter_path(...)` and `-/filter:v` (FFmpeg 7+/8+ file-backed filter option; `-filter_script:v` was removed in FFmpeg 8+/2026).
  - Pass narration text to PowerShell SAPI via `narration.txt` read with `[System.Text.Encoding]::UTF8` and a `-File run_tts.ps1` script.
- Clean up temporary working directories best-effort after rendering completes.
