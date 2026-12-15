---
name: gemini-prompt-tuning
description: >-
  Runbook for modifying Gemini AI series plan and episode script generation in
  src/services/gemini.rs, including structured JSON schemas, continuation batching
  for 30+ episodes, Vietnamese SEO metadata, defensive JSON fence stripping, and
  parser unit tests. Use when tuning prompts, models, or JSON parsing for Gemini.
---

# Gemini Prompt Tuning Runbook (`src/services/gemini.rs`)

## Current Architecture
- Endpoint: `https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent` via `call_gemini_json(...)`.
- Default model: `gemini-2.5-flash` (resolved by `resolve_model_name`, stripping any `models/` prefix).
- Generation config enforces `"responseMimeType": "application/json"` with `temperature: 0.7`, `maxOutputTokens: 16384` (plans) or `8192` (scripts).
- Public entrypoints:
  - `test_connection(settings, logger)`
  - `generate_series_plan(settings, request, logger) -> Result<SeriesPlan>`
  - `generate_episode_script(settings, plan, episode, logger) -> Result<EpisodeScript>`
  - `build_sample_episode_script(plan, episode) -> EpisodeScript` (offline Dry-Run fallback)
  - `strip_json_fences(raw)` / `parse_series_plan_response(raw, request)` / `parse_episode_script_response(raw, episode)`

## Tuning Guidelines

### 1. Modifying Plan Generation (`build_plan_prompt` & `parse_series_plan_response`)
- Keep `RawPlanResponse` and `RawEpisodeItem` fields annotated with `#[serde(default)]` so partial/missing LLM fields degrade gracefully instead of failing the entire batch.
- **Continuation Batching (30+ episodes):** `generate_series_plan` runs up to 2 continuation batches (`while plan.episodes.len() < target_count && batch_attempt < 2`) passing `existing_titles` to avoid duplicate topics. When changing the prompt:
  - Preserve `{start_index}`, `{count}`, and `{continuation_note}` placeholders.
  - Keep post-loop normalization of `ep.index` (`1..=N`), `ep.scheduled_date` (using `episodes_per_day`), and `ep.target_duration_mins.clamp(min_dur, max_dur)`.
- **SEO Constraints:**
  - `title`: max 85-90 chars (YouTube hard limit is 100 chars).
  - `description`: 2-4 sentences + CTA in target `language`.
  - `tags`: 5-10 concise tags (empty strings filtered during parse).

### 2. Modifying Episode Script & Slide Generation (`generate_episode_script`)
- `target_words` is computed as `((episode.target_duration_mins.max(1.0) * 135.0) as u32).clamp(250, 900)`. Adjust the WPM multiplier (`135.0`) carefully for Vietnamese pacing.
- Keep `narration_script` **plain spoken text** (explicitly forbid markdown `**`, `#`, stage directions like `[intro]`, or URLs) so Windows SAPI / TTS does not read punctuation aloud.
- Keep `slides` aligned with `SlideSpec` (`heading` <= 50 chars, 3-4 `bullets` <= 70 chars each, optional `code_snippet` <= 6 lines) so `video::build_slide_filter_script` fits inside 1280x720 without clipping.
- Keep `default_slides_from_episode(...)` fallback when Gemini returns an empty `slides` array.

### 3. Defensive JSON Parsing (`strip_json_fences`)
- Even with `responseMimeType: "application/json"`, models occasionally wrap output in ```` ```json ... ``` ```` or prepend prose.
- Never bypass `strip_json_fences(raw)` before `serde_json::from_str`.
- Keep error messages previewing only the first ~240 chars of cleaned output (never log API keys or full request URLs containing `?key=...`).

### 4. Adding/Updating Unit Tests
Whenever changing JSON schemas or parser fallbacks, add unit tests in `src/services/gemini.rs` covering:
- Fenced ```` ```json ```` and prose-wrapped payloads.
- Missing optional fields (`tags`, `code_snippet`, `slides`, `series_name`).
- Vietnamese UTF-8 characters preserved verbatim.

Run:
```powershell
cargo test services::gemini
cargo check
```
