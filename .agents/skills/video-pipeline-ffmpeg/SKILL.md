---
name: video-pipeline-ffmpeg
description: >-
  Runbook for customizing and upgrading the local audio/video rendering pipeline in
  src/services/video.rs, covering TTS engines (Windows SAPI, Edge-TTS, ElevenLabs),
  FFmpeg slide layouts, subtitles/SRT burn-in, BGM/intro/outro mixing, 720p/1080p encoding,
  and Dry-Run verification. Use when modifying TTS synthesis or FFmpeg video rendering.
---

# Video Pipeline & FFmpeg Runbook (`src/services/video.rs`)

## Current Pipeline Overview
`execute_episode_pipeline` (`src/services/engine.rs`) calls two functions in `src/services/video.rs`:
1. **`generate_tts_audio(settings, narration_script, work_dir, wav_path, fallback_secs, logger) -> Result<f64>`**
   - Writes UTF-8 `narration.txt` + `run_tts.ps1` inside `episode_work_dir(...)` (`output/<plan_id>/.tmp_ep_XX`).
   - Runs Windows PowerShell `System.Speech.Synthesis.SpeechSynthesizer` matching `settings.tts_voice`.
   - Falls back to silent PCM WAV via `ffmpeg -f lavfi -i anullsrc=r=44100:cl=stereo` if SAPI fails or produces `<= 1024` bytes.
   - Measures exact duration via `read_wav_duration_secs(wav_path)` (RIFF/WAV chunk parser).
2. **`render_video_from_audio(settings, plan_id, episode, script, work_dir, wav_path, audio_duration, logger) -> Result<PathBuf>`**
   - Calls `build_slide_filter_script(...)` to write UTF-8 `slide_XX_*.txt` files and `slides_filter.txt`.
   - Calls `build_ffmpeg_render_args(...)` and spawns `tokio::process::Command::new(&ffmpeg_bin)`.
   - Produces `output/<plan_id>/ep_XX.mp4` (`1280x720`, 24fps, `libx264`, `yuv420p`, `aac 192k`, `+faststart`, `-shortest`).
   - Temp `work_dir` is cleaned up in `engine.rs` after rendering.

## Core Invariants (Do Not Break)
- **Never** inline Vietnamese or arbitrary text into FFmpeg `drawtext=text=...` or PowerShell command-line strings. Always write UTF-8 files and escape paths with `escape_ffmpeg_filter_path(path)` (converts `\` -> `/` and escapes `:`, `'`, `,`, `;`).
- Always use `-/filter:v <path>` (FFmpeg 7+/8+ file-backed filter option; `-filter_script:v` was removed in FFmpeg 8+/2026) to avoid Windows command-line length limits.
- Always validate output file existence and non-zero size after FFmpeg exits.

## Common Upgrades

### 1. Upgrading TTS (e.g. Edge-TTS CLI or Cloud TTS API)
- Keep `generate_tts_audio(...)` returning `Result<f64>` (measured audio duration in seconds) and outputting a valid audio file at `wav_path` (if an external TTS outputs MP3, transcode to PCM WAV via `ffmpeg -y -i raw.mp3 -ar 44100 -ac 2 -c:a pcm_s16le narration.wav` so `read_wav_duration_secs` keeps working).
- Preserve the Windows SAPI / FFmpeg silent fallback chain so Dry-Run still works offline.
- Never log cloud TTS API keys via `AppLogger`.

### 2. Customizing Slide Layout or Upgrading to 1080p
- Resolution is set in `build_ffmpeg_render_args`: `color=c=0x0F172A:s=1280x720:r=24:d={dur_str}`.
- If changing to `1920x1080`, scale all `drawbox` and `drawtext` coordinates, font sizes, and `wrap_text(..., max_chars)` widths in `build_slide_filter_script(...)` proportionally (1.5x).
- Keep `find_ui_font_path()` (`segoeui.ttf`) and `find_mono_font_path()` (`consola.ttf`) so Vietnamese diacritics render cleanly.

### 3. Adding Subtitles (SRT) or Background Music (BGM)
- **SRT Burn-in:** Generate `subtitles.srt` (UTF-8) inside `work_dir` from `narration_script` timing, then append `subtitles=<escaped_srt_path>:force_style='FontName=Segoe UI,FontSize=20'` to the filtergraph in `build_slide_filter_script`.
- **BGM Mixing:** Add `-stream_loop -1 -i <bgm_path>` as input `2`, replace `-map 1:a:0` with `-filter_complex "[2:a]volume=0.12[bgm];[1:a][bgm]amix=inputs=2:duration=first:dropout_transition=2[aout]"` and `-map "[aout]"`.

## Verification Checklist
1. Run unit tests for path escaping, text wrapping, FFmpeg args, and WAV duration parsing:
   ```powershell
   cargo test services::video
   cargo check
   ```
2. Test end-to-end safely with **Dry Run ON** in the Planner UI ("Chạy 1 tập") and verify:
   - `output/<plan_id>/ep_XX.mp4` is created and playable.
   - Vietnamese diacritics render cleanly on slides.
   - Audio and slide transitions stay synchronized until the end of narration.
