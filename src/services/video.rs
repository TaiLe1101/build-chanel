use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use anyhow::{anyhow, Context, Result};
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::process::Command;
use uuid::Uuid;

use crate::logger::AppLogger;
use crate::models::{
    AiSkill, AppSettings, CitVoiceInfo, Episode, GeminiBackend, DEFAULT_CIT_VOICE_URL,
};
use crate::services::gemini::{self, EpisodeScript, SlideSpec};

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x08000000;

pub const REMOTION_TEMPLATE_DIR: &str = "remotion-template";
pub const REMOTION_COMPOSITION_ID: &str = "AutoEpisodeVideo";
pub const REMOTION_GENERATED_COMPOSITION_ID: &str = "GeneratedEpisodeVideo";
pub const REMOTION_VERTICAL_COMPOSITION_ID: &str = "GeneratedEpisodeVertical";
pub const REMOTION_THUMBNAIL_COMPOSITION_ID: &str = "EpisodeThumbnail";
const GENERATED_EPISODE_REL_PATH: &str = "src/AutoEpisodeVideo/GeneratedEpisode.tsx";
const GENERATED_EPISODE_VERTICAL_REL_PATH: &str =
    "src/AutoEpisodeVideo/GeneratedEpisodeVertical.tsx";
const DEFAULT_GENERATED_EPISODE_STUB: &str = r#"import React from "react";
import { AutoEpisodeProps, AutoEpisodeVideo } from "./AutoEpisodeVideo";

export const GeneratedEpisode: React.FC<AutoEpisodeProps> = (props) => {
  return <AutoEpisodeVideo {...props} />;
};
"#;
const AGY_PASS2_TIMEOUT_SECS: u64 = 600;
pub const AGY_PASS2_MAX_ATTEMPTS: usize = 3;
const AGY_PASS2_RETRY_DELAY: Duration = Duration::from_secs(2);
pub const SLIDE_GAP_SECS: f64 = 0.35;
const DEFAULT_WAV_SAMPLE_RATE: u32 = 48_000;
const UNIFORM_WAV_CHANNELS: u16 = 1;

/// Exact measured audio window for a single slide in the final concatenated narration WAV.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TimedSlideCue {
    pub slide_index: usize,
    pub start_secs: f64,
    pub end_secs: f64,
    pub duration_secs: f64,
}

/// Exact subtitle cue strictly bounded within its owning slide's spoken audio window.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TimedSubtitleCue {
    #[serde(rename = "startSecs", alias = "start_secs")]
    pub start_secs: f64,
    #[serde(rename = "endSecs", alias = "end_secs")]
    pub end_secs: f64,
    pub text: String,
}

/// Result returned by per-slide CIT Voice Studio synthesis.
#[derive(Debug, Clone)]
pub struct TtsSynthesisResult {
    pub wav_path: PathBuf,
    pub total_duration_secs: f64,
    pub slide_timings: Vec<TimedSlideCue>,
    pub subtitles: Vec<TimedSubtitleCue>,
}

/// Structured episode metadata persisted to `output/<plan_id>/ep_XX_metadata.json`
/// after Stage 1 (script) and updated after Stage 2 (TTS audio + exact per-slide timings).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct EpisodeMetadata {
    pub plan_id: String,
    pub episode_id: String,
    pub index: usize,
    pub title: String,
    pub description: String,
    pub tags: Vec<String>,
    pub target_duration_mins: f32,
    pub scheduled_date: String,
    pub scheduled_time: String,
    pub content_outline: String,
    pub narration_script: String,
    pub slides: Vec<SlideSpec>,
    pub audio_path: Option<String>,
    pub duration_secs: Option<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub slide_timings: Vec<TimedSlideCue>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub subtitles: Vec<TimedSubtitleCue>,
}

/// Returns the canonical path `output/<plan_id>/ep_{index:02}_metadata.json`.
pub fn episode_metadata_path(
    settings: &AppSettings,
    plan_id: &str,
    episode_index: usize,
) -> PathBuf {
    let out_base = if settings.output_dir.trim().is_empty() {
        PathBuf::from("output")
    } else {
        PathBuf::from(settings.output_dir.trim())
    };
    out_base
        .join(plan_id)
        .join(format!("ep_{:02}_metadata.json", episode_index))
}

/// Returns the canonical SRT subtitle path `output/<plan_id>/ep_{index:02}.srt`
/// right next to `ep_{index:02}.mp4`.
pub fn episode_srt_path(settings: &AppSettings, plan_id: &str, episode_index: usize) -> PathBuf {
    let out_base = if settings.output_dir.trim().is_empty() {
        PathBuf::from("output")
    } else {
        PathBuf::from(settings.output_dir.trim())
    };
    out_base
        .join(plan_id)
        .join(format!("ep_{:02}.srt", episode_index))
}

/// Returns the canonical YouTube thumbnail PNG path `output/<plan_id>/ep_{index:02}_thumbnail.png`.
pub fn episode_thumbnail_path(
    settings: &AppSettings,
    plan_id: &str,
    episode_index: usize,
) -> PathBuf {
    let out_base = if settings.output_dir.trim().is_empty() {
        PathBuf::from("output")
    } else {
        PathBuf::from(settings.output_dir.trim())
    };
    out_base
        .join(plan_id)
        .join(format!("ep_{:02}_thumbnail.png", episode_index))
}

fn format_srt_timestamp(secs: f64) -> String {
    let clamped = if secs.is_finite() && secs > 0.0 {
        secs
    } else {
        0.0
    };
    let total_ms = (clamped * 1000.0).round() as u64;
    let ms = total_ms % 1000;
    let total_s = total_ms / 1000;
    let s = total_s % 60;
    let m = (total_s / 60) % 60;
    let h = total_s / 3600;
    format!("{h:02}:{m:02}:{s:02},{ms:03}")
}

/// Formats `TimedSubtitleCue` entries into standard UTF-8 SubRip (`.srt`) content.
pub fn format_srt(cues: &[TimedSubtitleCue]) -> String {
    let mut out = String::new();
    let mut seq = 1usize;
    for cue in cues {
        let text = cue.text.trim();
        if text.is_empty() {
            continue;
        }
        let start = format_srt_timestamp(cue.start_secs);
        let end = format_srt_timestamp(cue.end_secs.max(cue.start_secs + 0.01));
        out.push_str(&format!("{seq}\n{start} --> {end}\n{text}\n\n"));
        seq += 1;
    }
    out
}

/// Writes `output/<plan_id>/ep_{index:02}.srt` as UTF-8 SubRip subtitles.
pub fn write_episode_srt(
    settings: &AppSettings,
    plan_id: &str,
    episode_index: usize,
    cues: &[TimedSubtitleCue],
) -> Result<PathBuf> {
    let path = episode_srt_path(settings, plan_id, episode_index);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("Không thể tạo thư mục output '{}'", parent.display()))?;
    }
    let content = format_srt(cues);
    fs::write(&path, content.as_bytes())
        .with_context(|| format!("Không thể ghi file phụ đề SRT '{}'", path.display()))?;
    Ok(path)
}

/// Builds an `EpisodeMetadata` snapshot for JSON export.
pub fn build_episode_metadata(
    plan_id: &str,
    episode: &Episode,
    script: &EpisodeScript,
    audio_path: Option<&Path>,
    duration_secs: Option<f64>,
    slide_timings: Option<&[TimedSlideCue]>,
    subtitles: Option<&[TimedSubtitleCue]>,
) -> EpisodeMetadata {
    EpisodeMetadata {
        plan_id: plan_id.to_string(),
        episode_id: episode.id.clone(),
        index: episode.index,
        title: if script.title.trim().is_empty() {
            episode.title.clone()
        } else {
            script.title.clone()
        },
        description: if script.description.trim().is_empty() {
            episode.description.clone()
        } else {
            script.description.clone()
        },
        tags: if script.tags.is_empty() {
            episode.tags.clone()
        } else {
            script.tags.clone()
        },
        target_duration_mins: episode.target_duration_mins,
        scheduled_date: episode.scheduled_date.clone(),
        scheduled_time: episode.scheduled_time.clone(),
        content_outline: episode.content_outline.clone(),
        narration_script: if script.narration_script.trim().is_empty() {
            episode.narration_script.clone()
        } else {
            script.narration_script.clone()
        },
        slides: script.slides.clone(),
        audio_path: audio_path.map(|p| p.to_string_lossy().to_string()),
        duration_secs,
        slide_timings: slide_timings.map(|s| s.to_vec()).unwrap_or_default(),
        subtitles: subtitles.map(|s| s.to_vec()).unwrap_or_default(),
    }
}

/// Writes `output/<plan_id>/ep_{index:02}_metadata.json` as pretty UTF-8 JSON.
pub fn write_episode_metadata_json(
    settings: &AppSettings,
    plan_id: &str,
    episode: &Episode,
    script: &EpisodeScript,
    audio_path: Option<&Path>,
    duration_secs: Option<f64>,
    slide_timings: Option<&[TimedSlideCue]>,
    subtitles: Option<&[TimedSubtitleCue]>,
) -> Result<PathBuf> {
    let path = episode_metadata_path(settings, plan_id, episode.index);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("Không thể tạo thư mục output '{}'", parent.display()))?;
    }
    let metadata = build_episode_metadata(
        plan_id,
        episode,
        script,
        audio_path,
        duration_secs,
        slide_timings,
        subtitles,
    );
    let json = serde_json::to_string_pretty(&metadata)
        .context("Không thể serialize EpisodeMetadata sang JSON")?;
    fs::write(&path, json)
        .with_context(|| format!("Không thể ghi file metadata '{}'", path.display()))?;
    Ok(path)
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct RemotionSlideProp {
    pub heading: String,
    pub bullets: Vec<String>,
    #[serde(rename = "codeSnippet")]
    pub code_snippet: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub narration: Option<String>,
    #[serde(rename = "startSecs", skip_serializing_if = "Option::is_none")]
    pub start_secs: Option<f64>,
    #[serde(rename = "endSecs", skip_serializing_if = "Option::is_none")]
    pub end_secs: Option<f64>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct RemotionEpisodeProps {
    #[serde(rename = "channelName")]
    pub channel_name: String,
    #[serde(rename = "episodeIndex")]
    pub episode_index: usize,
    pub title: String,
    pub description: String,
    #[serde(rename = "audioPath")]
    pub audio_path: String,
    #[serde(rename = "durationInSecs")]
    pub duration_in_secs: f64,
    #[serde(rename = "narrationScript")]
    pub narration_script: String,
    pub slides: Vec<RemotionSlideProp>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subtitles: Option<Vec<TimedSubtitleCue>>,
}

/// Builds the JSON props payload expected by `remotion-template`'s 16:9 `AutoEpisodeVideo` composition.
pub fn build_remotion_episode_props(
    settings: &AppSettings,
    episode: &Episode,
    script: &EpisodeScript,
    audio_public_rel_path: &str,
    duration_secs: f64,
    slide_timings: Option<&[TimedSlideCue]>,
    subtitles: Option<&[TimedSubtitleCue]>,
) -> RemotionEpisodeProps {
    let channel_name = if settings.youtube_channel_name.trim().is_empty() {
        "AUTO YOUTUBE STUDIO".to_string()
    } else {
        settings.youtube_channel_name.trim().to_string()
    };

    let timing_for = |idx: usize| -> (Option<f64>, Option<f64>) {
        slide_timings
            .and_then(|list| {
                list.iter()
                    .find(|c| c.slide_index == idx)
                    .or_else(|| list.get(idx))
            })
            .map(|c| (Some(c.start_secs), Some(c.end_secs)))
            .unwrap_or((None, None))
    };

    let slides = if script.slides.is_empty() {
        let (start_secs, end_secs) = timing_for(0);
        vec![RemotionSlideProp {
            heading: if script.title.trim().is_empty() {
                format!("Episode #{:02}", episode.index)
            } else {
                script.title.trim().to_string()
            },
            bullets: vec![channel_name.clone()],
            code_snippet: None,
            narration: {
                let trimmed = script.narration_script.trim();
                (!trimmed.is_empty()).then(|| trimmed.to_string())
            },
            start_secs,
            end_secs,
        }]
    } else {
        script
            .slides
            .iter()
            .enumerate()
            .map(|(idx, s)| {
                let (start_secs, end_secs) = timing_for(idx);
                RemotionSlideProp {
                    heading: s.heading.clone(),
                    bullets: s.bullets.clone(),
                    code_snippet: s
                        .code_snippet
                        .as_deref()
                        .map(str::trim)
                        .filter(|c| !c.is_empty())
                        .map(str::to_string),
                    narration: {
                        let trimmed = s.narration.trim();
                        (!trimmed.is_empty()).then(|| trimmed.to_string())
                    },
                    start_secs,
                    end_secs,
                }
            })
            .collect()
    };

    let subs_opt = subtitles
        .filter(|list| !list.is_empty())
        .map(|list| list.to_vec());

    RemotionEpisodeProps {
        channel_name,
        episode_index: episode.index,
        title: if script.title.trim().is_empty() {
            episode.title.clone()
        } else {
            script.title.clone()
        },
        description: if script.description.trim().is_empty() {
            episode.description.clone()
        } else {
            script.description.clone()
        },
        audio_path: audio_public_rel_path.replace('\\', "/"),
        duration_in_secs: duration_secs.max(3.0),
        narration_script: script.narration_script.clone(),
        slides,
        subtitles: subs_opt,
    }
}

/// Checks whether a valid, dependency-installed `remotion-template` directory exists under `base`.
pub fn find_remotion_template_dir_in(base: &Path) -> Option<PathBuf> {
    let candidate = base.join(REMOTION_TEMPLATE_DIR);
    if candidate.join("package.json").is_file()
        && candidate.join("src").join("Root.tsx").is_file()
        && candidate.join("node_modules").is_dir()
    {
        Some(candidate)
    } else {
        None
    }
}

/// Locates the local `remotion-template` directory relative to the current working directory.
pub fn find_remotion_template_dir() -> Option<PathBuf> {
    std::env::current_dir()
        .ok()
        .and_then(|cwd| find_remotion_template_dir_in(&cwd))
}

/// Builds the CLI arguments passed to `npx` to render a 16:9 Remotion composition MP4.
pub fn build_remotion_render_args_for(
    composition_id: &str,
    output_path: &Path,
    props_path: &Path,
) -> Vec<String> {
    vec![
        "remotion".to_string(),
        "render".to_string(),
        composition_id.to_string(),
        output_path.to_string_lossy().to_string(),
        format!("--props={}", props_path.to_string_lossy()),
        "--codec=h264".to_string(),
        "--pixel-format=yuv420p".to_string(),
        "--audio-codec=aac".to_string(),
        "--overwrite".to_string(),
    ]
}

/// Builds the CLI arguments passed to `npx` to render the 16:9 `AutoEpisodeVideo` MP4.
pub fn build_remotion_render_args(output_path: &Path, props_path: &Path) -> Vec<String> {
    build_remotion_render_args_for(REMOTION_COMPOSITION_ID, output_path, props_path)
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct RemotionThumbnailProps {
    pub title: String,
    #[serde(rename = "highlightTags")]
    pub highlight_tags: Vec<String>,
    #[serde(rename = "codeSnippet")]
    pub code_snippet: Option<String>,
    #[serde(rename = "episodeIndex")]
    pub episode_index: usize,
}

/// Builds the JSON props payload expected by `remotion-template`'s 1280x720 `EpisodeThumbnail` still.
pub fn build_remotion_thumbnail_props(
    episode: &Episode,
    slides: &[SlideSpec],
) -> RemotionThumbnailProps {
    let title = if episode.title.trim().is_empty() {
        format!("Tập {:02}", episode.index)
    } else {
        episode.title.trim().to_string()
    };

    let mut highlight_tags: Vec<String> = episode
        .tags
        .iter()
        .map(|t| t.trim())
        .filter(|t| !t.is_empty() && t.chars().count() <= 24)
        .take(3)
        .map(str::to_string)
        .collect();

    if highlight_tags.is_empty() {
        highlight_tags = slides
            .iter()
            .map(|s| s.heading.trim())
            .filter(|h| !h.is_empty())
            .take(2)
            .map(|h| h.chars().take(22).collect::<String>())
            .collect();
    }

    let code_snippet = slides
        .iter()
        .filter_map(|s| s.code_snippet.as_deref())
        .map(str::trim)
        .find(|c| !c.is_empty())
        .map(str::to_string);

    RemotionThumbnailProps {
        title,
        highlight_tags,
        code_snippet,
        episode_index: episode.index.max(1),
    }
}

/// Builds the CLI arguments passed to `npx` to render a 1280x720 PNG thumbnail via `remotion still`.
pub fn build_remotion_still_args(
    composition_id: &str,
    output_path: &Path,
    props_path: &Path,
) -> Vec<String> {
    vec![
        "remotion".to_string(),
        "still".to_string(),
        composition_id.to_string(),
        output_path.to_string_lossy().to_string(),
        format!("--props={}", props_path.to_string_lossy()),
        "--image-format=png".to_string(),
        "--overwrite".to_string(),
    ]
}

async fn render_thumbnail_with_ffmpeg(
    settings: &AppSettings,
    props: &RemotionThumbnailProps,
    work_dir: &Path,
    output_path: &Path,
) -> Result<()> {
    let ui_font = find_ui_font_path();
    let ui_font_opt = ui_font
        .as_deref()
        .map(|p| format!("fontfile='{}':", escape_ffmpeg_filter_path(p)))
        .unwrap_or_default();

    let title_path = work_dir.join("thumb_title.txt");
    let wrapped_title = wrap_text(&props.title, 26);
    fs::write(&title_path, wrapped_title.as_bytes())
        .with_context(|| format!("Không thể ghi file tiêu đề thumbnail '{}'", title_path.display()))?;

    let mut filters: Vec<String> = vec![
        // Left amber accent bar
        "drawbox=x=0:y=0:w=16:h=720:color=0xF5C04F:t=fill".to_string(),
        // Elevated right visual frame
        "drawbox=x=820:y=108:w=396:h=504:color=0x1B1F26@0.95:t=fill".to_string(),
        "drawbox=x=820:y=108:w=396:h=504:color=0x323946:t=2".to_string(),
        // Warm underline accent
        "drawbox=x=76:y=560:w=220:h=10:color=0xD97757:t=fill".to_string(),
    ];

    if !props.highlight_tags.is_empty() {
        let tags_line = props
            .highlight_tags
            .iter()
            .take(3)
            .map(|t| t.to_uppercase())
            .collect::<Vec<_>>()
            .join("   •   ");
        let tags_path = work_dir.join("thumb_tags.txt");
        fs::write(&tags_path, tags_line.as_bytes()).with_context(|| {
            format!("Không thể ghi file tag thumbnail '{}'", tags_path.display())
        })?;
        filters.push(format!(
            "drawtext={font}textfile='{file}':fontcolor=0xF5C04F:fontsize=26:x=76:y=120",
            font = ui_font_opt,
            file = escape_ffmpeg_filter_path(&tags_path),
        ));
    }

    filters.push(format!(
        "drawtext={font}textfile='{file}':fontcolor=0xF8FAFC:fontsize=56:line_spacing=14:x=76:y=196",
        font = ui_font_opt,
        file = escape_ffmpeg_filter_path(&title_path),
    ));

    let filter_script_path = work_dir.join("thumb_filter.txt");
    fs::write(&filter_script_path, filters.join(",\n")).with_context(|| {
        format!(
            "Không thể ghi FFmpeg thumbnail filter '{}'",
            filter_script_path.display()
        )
    })?;

    let ffmpeg_bin = resolve_ffmpeg_bin(settings);
    let args = vec![
        "-y".to_string(),
        "-f".to_string(),
        "lavfi".to_string(),
        "-i".to_string(),
        "color=c=0x111318:s=1280x720:r=1:d=1".to_string(),
        "-/filter:v".to_string(),
        filter_script_path.to_string_lossy().to_string(),
        "-frames:v".to_string(),
        "1".to_string(),
        output_path.to_string_lossy().to_string(),
    ];

    let mut cmd = Command::new(&ffmpeg_bin);
    cmd.args(&args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(target_os = "windows")]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let output = cmd.output().await.with_context(|| {
        format!(
            "Không thể chạy FFmpeg tại '{}' để tạo thumbnail dự phòng",
            ffmpeg_bin
        )
    })?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let tail: String = stderr
            .lines()
            .rev()
            .take(6)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect::<Vec<_>>()
            .join(" | ");
        return Err(anyhow!("FFmpeg tạo thumbnail thất bại: {tail}"));
    }

    let file_size = fs::metadata(output_path).map(|m| m.len()).unwrap_or(0);
    if file_size == 0 {
        return Err(anyhow!(
            "FFmpeg hoàn tất nhưng file thumbnail '{}' bị rỗng.",
            output_path.display()
        ));
    }

    Ok(())
}

/// Auto-generates a crisp 1280x720 YouTube thumbnail PNG (`output/<plan_id>/ep_{index:02}_thumbnail.png`)
/// via Remotion `still` (`EpisodeThumbnail`), falling back cleanly to a 1-frame FFmpeg PNG render.
pub async fn generate_episode_thumbnail(
    settings: &AppSettings,
    plan_id: &str,
    episode: &Episode,
    slides: &[SlideSpec],
    work_dir: &Path,
    logger: &AppLogger,
) -> Result<PathBuf> {
    let output_path = episode_thumbnail_path(settings, plan_id, episode.index);
    if let Some(parent) = output_path.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("Không thể tạo thư mục thumbnail '{}'", parent.display()))?;
    }
    let abs_output = to_absolute_path(&output_path)?;
    let abs_work_dir = to_absolute_path(work_dir)?;
    fs::create_dir_all(&abs_work_dir).with_context(|| {
        format!(
            "Không thể tạo thư mục tạm thumbnail '{}'",
            abs_work_dir.display()
        )
    })?;

    let props = build_remotion_thumbnail_props(episode, slides);
    let props_path = abs_work_dir.join("thumbnail_props.json");
    let props_json = serde_json::to_string_pretty(&props)
        .context("Không thể serialize thumbnail_props.json")?;
    fs::write(&props_path, props_json).with_context(|| {
        format!(
            "Không thể ghi file thumbnail props '{}'",
            props_path.display()
        )
    })?;

    if !cfg!(test) {
        if let Some(remotion_dir) = find_remotion_template_dir() {
            logger.step(
                "Video/Thumbnail",
                format!(
                    "Đang tạo thumbnail 1280x720 bằng Remotion still ({}) cho Tập #{}...",
                    REMOTION_THUMBNAIL_COMPOSITION_ID, episode.index
                ),
            );
            let args = build_remotion_still_args(
                REMOTION_THUMBNAIL_COMPOSITION_ID,
                &abs_output,
                &props_path,
            );
            match run_npx_in_remotion(&remotion_dir, &args).await {
                Ok(out) if out.status.success() => {
                    let size = fs::metadata(&abs_output).map(|m| m.len()).unwrap_or(0);
                    if size > 0 {
                        return Ok(output_path);
                    }
                    logger.warn(
                        "Video/Thumbnail",
                        "Remotion still hoàn tất nhưng file PNG rỗng. Chuyển sang FFmpeg 1-frame dự phòng...",
                    );
                }
                Ok(out) => {
                    let stderr = String::from_utf8_lossy(&out.stderr);
                    let stdout = String::from_utf8_lossy(&out.stdout);
                    let combined = if stderr.trim().is_empty() {
                        stdout
                    } else {
                        stderr
                    };
                    let tail: String = combined
                        .lines()
                        .rev()
                        .take(4)
                        .collect::<Vec<_>>()
                        .into_iter()
                        .rev()
                        .collect::<Vec<_>>()
                        .join(" | ");
                    logger.warn(
                        "Video/Thumbnail",
                        format!(
                            "Remotion still không thành công ({tail}). Chuyển sang FFmpeg 1-frame dự phòng..."
                        ),
                    );
                }
                Err(err) => {
                    logger.warn(
                        "Video/Thumbnail",
                        format!(
                            "Không thể chạy Remotion still ({err}). Chuyển sang FFmpeg 1-frame dự phòng..."
                        ),
                    );
                }
            }
        }
    }

    logger.step(
        "Video/Thumbnail",
        format!(
            "Đang tạo thumbnail 1280x720 dự phòng bằng FFmpeg cho Tập #{}...",
            episode.index
        ),
    );
    render_thumbnail_with_ffmpeg(settings, &props, &abs_work_dir, &abs_output).await?;
    Ok(output_path)
}

/// Builds the Pass 2 prompt for Antigravity CLI (`agy`) to generate a bespoke 16:9
/// Remotion scene in `src/AutoEpisodeVideo/GeneratedEpisode.tsx`.
pub fn build_agy_video_pass2_prompt(
    settings: &AppSettings,
    metadata_abs_path: &Path,
    audio_rel_path: &str,
    duration_secs: f64,
) -> String {
    let task_prompt = format!(
        r#"Hãy đọc file metadata JSON tập phim tại đường dẫn tuyệt đối:
`{meta_path}`

Thông tin kỹ thuật video 16:9 (1920x1080 @ 30fps):
- Đường dẫn audio trong thư mục `public/` của Remotion (truyền qua `props.audioPath`): `{audio_rel_path}`
- Thời lượng audio thực tế (`duration_secs` / `props.durationInSecs`): `{duration_secs:.2}` giây
- File duy nhất được phép chỉnh sửa: `src/AutoEpisodeVideo/GeneratedEpisode.tsx`

Yêu cầu TypeScript & Remotion BẮT BUỘC:
1. Export chính xác:
   `export const GeneratedEpisode: React.FC<AutoEpisodeProps> = (props) => {{ ... }};`
2. Import kiểu `AutoEpisodeProps` từ `./AutoEpisodeVideo` và bảng màu `WB`, `MONO_FONT` từ `./theme` (có thể dùng `useVietnameseFont` từ `./useVietnameseFont` và `SfxTrack` từ `../sfx/SfxTrack`).
3. Nếu `props.audioPath` không rỗng, phát audio bằng `<Audio src={{staticFile(props.audioPath)}} />`.
4. CẮT CẢNH VI MÔ 1:1 (1:1 Micro-Scene Cuts):
   - Mỗi `<Sequence from={{Math.round(startSecs * fps)}} durationInFrames={{...}}>` PHẢI khớp 1:1 với `slide_timings[i]` (`startSecs` -> `endSecs`, hoặc `props.slides[i].startSecs`/`endSecs` — các cảnh vi mô nhịp nhanh 3–7 giây) tương ứng chính xác với `slides[i].narration`.
5. BIÊN ĐẠO CHUYỂN ĐỘNG ĐI THEO TỪNG CÂU CHỮ (Sentence-by-Sentence Kinetic Choreography):
   - Đọc mảng `subtitles` (`startSecs`, `endSecs`, `text`) từ metadata JSON / `props.subtitles` để làm **mốc kích hoạt nhịp hình ảnh (word/sentence timing triggers)** — TUYỆT ĐỐI KHÔNG render thành thanh phụ đề chữ ở dưới đáy màn hình!
   - Mỗi khi một câu/cụm lời thoại mới bắt đầu (`frame >= Math.round(cue.startSecs * fps)`), hãy kích hoạt ngay một nhịp thị giác sắc nét trên canvas: xuất hiện đúng node sơ đồ tương ứng, vẽ đường nối SVG (`strokeDashoffset`), bật pop từ khóa động (kinetic keyword) hoặc bộ đếm số liệu (metric counter), tô sáng đúng dòng code đang nói, chuyển trạng thái so sánh (comparison state), hoặc đổi góc máy (`interpolate` zoom/pan).
   - KHÔNG BAO GIỜ để khung hình chết/tĩnh quá 2–3 giây: kết hợp chuyển động camera nhẹ liên tục, luồng hạt/mũi tên dữ liệu chuyển động, phần tử vào theo hiệu ứng `spring` lệch nhịp (staggered), chuyển cảnh dứt khoát 6–10 frame và micro-hit âm thanh bằng `SfxTrack` ở các nhịp hình ảnh quan trọng.
6. KHUNG HÌNH SẠCH (Clean Canvas — Không mâu thuẫn):
   - TUYỆT ĐỐI KHÔNG render thanh phụ đề (subtitle bar) dưới đáy, thanh header/top bar, bộ đếm tập/slide (`EP 01 · 02/08`), timestamp, nhãn pill metadata hay watermark tên kênh.
   - Dành 100% khung hình 1920x1080 Dark Engineering Whiteboard (`#111318`, lưới kỹ thuật mờ, sơ đồ/so sánh/code/metric bespoke) cho motion graphics giàu chiều sâu, chỉ giữ duy nhất 1 thanh tiến trình mỏng `2px` sát mép dưới.
7. Không tạo/sửa bất kỳ file nào khác ngoài `src/AutoEpisodeVideo/GeneratedEpisode.tsx`. Đảm bảo code biên dịch sạch 0 lỗi với `npx tsc --noEmit`."#,
        meta_path = metadata_abs_path.to_string_lossy(),
        audio_rel_path = audio_rel_path,
        duration_secs = duration_secs,
    );

    gemini::prepend_cli_system_prompt(&settings.cli_system_prompt_video, &task_prompt)
}

/// Filters enabled AI skills by target video aspect ratio (`16:9` vs `9:16`) and scripting scope.
pub fn filter_skills_for_aspect(skills: &[AiSkill], is_vertical: bool) -> Vec<AiSkill> {
    skills
        .iter()
        .filter(|s| {
            s.enabled
                && !s.content.trim().is_empty()
                && s.scope.applies_to_scripting()
                && if is_vertical {
                    s.aspect_ratio.applies_to_9x16()
                } else {
                    s.aspect_ratio.applies_to_16x9()
                }
        })
        .cloned()
        .collect()
}

/// Builds the Pass 2 prompt for Antigravity CLI (`agy`) to generate a bespoke 9:16 vertical
/// (`1080x1920 @ 30fps`) Remotion scene in `src/AutoEpisodeVideo/GeneratedEpisodeVertical.tsx`.
pub fn build_agy_vertical_video_pass2_prompt(
    settings: &AppSettings,
    metadata_abs_path: &Path,
    audio_rel_path: &str,
    duration_secs: f64,
    vertical_skills: &[AiSkill],
) -> String {
    let mut skills_section = String::new();
    if !vertical_skills.is_empty() {
        skills_section.push_str("\n\n=== AI SKILLS ÁP DỤNG CHO VIDEO DỌC 9:16 ===\n");
        for sk in vertical_skills {
            skills_section.push_str(&format!(
                "\n[Skill: {} | Khung hình: {} | Style: {}]\n{}\n",
                sk.name,
                sk.aspect_ratio.short_label(),
                sk.style.label(),
                sk.content.trim()
            ));
        }
    }

    let task_prompt = format!(
        r#"Hãy đọc file metadata JSON tập phim tại đường dẫn tuyệt đối:
`{meta_path}`

Thông tin kỹ thuật video dọc 9:16 cho TikTok / YouTube Shorts (1080x1920 @ 30fps):
- Đường dẫn audio trong thư mục `public/` của Remotion (truyền qua `props.audioPath`): `{audio_rel_path}`
- Thời lượng audio thực tế (`duration_secs` / `props.durationInSecs`): `{duration_secs:.2}` giây
- File duy nhất được phép chỉnh sửa: `src/AutoEpisodeVideo/GeneratedEpisodeVertical.tsx`

Yêu cầu TypeScript & Remotion 9:16 BẮT BUỘC:
1. Export chính xác:
   `export const GeneratedEpisodeVertical: React.FC<AutoEpisodeProps> = (props) => {{ ... }};`
2. Import kiểu `AutoEpisodeProps` từ `./AutoEpisodeVideo` và bảng màu `WB`, `MONO_FONT` từ `./theme` (có thể dùng `useVietnameseFont` từ `./useVietnameseFont` và `SfxTrack` từ `../sfx/SfxTrack`).
3. Nếu `props.audioPath` không rỗng, phát audio bằng `<Audio src={{staticFile(props.audioPath)}} />`.
4. BỐ CỤC DỌC 9:16 AN TOÀN CHO TIKTOK / SHORTS:
   - Giữ trống tối thiểu `180px` phía trên, `340px` phía dưới (tránh caption/nhạc TikTok), và `140px` mép phải (tránh nút Tim/Comment/Share).
   - Thiết kế sơ đồ theo chiều dọc (Top -> Bottom), chữ to rõ dễ đọc trên điện thoại.
5. CẮT CẢNH VI MÔ 1:1 & BIÊN ĐẠO THEO TỪNG CÂU CHỮ:
   - Mỗi `<Sequence>` khớp 1:1 với `slide_timings[i]`.
   - Dùng `subtitles[].startSecs` làm mốc kích hoạt chuyển động (KHÔNG vẽ thanh phụ đề dưới đáy, giữ Clean Canvas + thanh tiến trình 3px sát đáy).
6. Không tạo/sửa bất kỳ file nào khác ngoài `src/AutoEpisodeVideo/GeneratedEpisodeVertical.tsx`. Đảm bảo biên dịch sạch 0 lỗi với `npx tsc --noEmit`.{skills_section}"#,
        meta_path = metadata_abs_path.to_string_lossy(),
        audio_rel_path = audio_rel_path,
        duration_secs = duration_secs,
        skills_section = skills_section,
    );

    gemini::prepend_cli_system_prompt(&settings.cli_system_prompt_video, &task_prompt)
}

async fn try_agy_pass2_vertical_and_render(
    remotion_dir: &Path,
    settings: &AppSettings,
    episode: &Episode,
    metadata_json_path: &Path,
    audio_rel_path: &str,
    audio_duration_secs: f64,
    abs_output: &Path,
    props_path: &Path,
    vertical_skills: &[AiSkill],
    logger: &AppLogger,
) -> Result<()> {
    let generated_file = remotion_dir.join(GENERATED_EPISODE_VERTICAL_REL_PATH);
    let original_stub = fs::read_to_string(&generated_file).unwrap_or_default();

    let abs_meta = to_absolute_path(metadata_json_path)?;
    let pass2_prompt = build_agy_vertical_video_pass2_prompt(
        settings,
        &abs_meta,
        audio_rel_path,
        audio_duration_secs,
        vertical_skills,
    );
    let mut extra_dirs: Vec<&Path> = Vec::new();
    if let Some(meta_parent) = abs_meta.parent() {
        extra_dirs.push(meta_parent);
    }

    let pass2_result: Result<()> = async {
        logger.step(
            "Video/AgyPass2-9x16",
            format!(
                "Bước 2 (9:16): Đang gọi agy CLI viết Remotion dọc 1080x1920 cho Tập #{}...",
                episode.index
            ),
        );

        let _summary = gemini::run_agy_cli_agent_task(
            settings,
            remotion_dir,
            &extra_dirs,
            &pass2_prompt,
            AGY_PASS2_TIMEOUT_SECS,
            logger,
        )
        .await?;

        let tsc_args = vec!["tsc".to_string(), "--noEmit".to_string()];
        let tsc_out = run_npx_in_remotion(remotion_dir, &tsc_args).await?;
        if !tsc_out.status.success() {
            let stdout = String::from_utf8_lossy(&tsc_out.stdout);
            let stderr = String::from_utf8_lossy(&tsc_out.stderr);
            let combined = if stdout.trim().is_empty() { stderr } else { stdout };
            let tail: String = combined.lines().take(8).collect::<Vec<_>>().join(" | ");
            return Err(anyhow!("Kiểm tra tsc --noEmit (9:16) thất bại: {tail}"));
        }

        logger.step(
            "Video/Remotion-9x16",
            format!(
                "TypeScript hợp lệ (0 lỗi)! Đang render composition '{}' (1080x1920 @ 30fps) cho Tập #{}...",
                REMOTION_VERTICAL_COMPOSITION_ID, episode.index
            ),
        );

        run_remotion_composition_render(
            remotion_dir,
            REMOTION_VERTICAL_COMPOSITION_ID,
            abs_output,
            props_path,
        )
        .await?;

        Ok(())
    }
    .await;

    // Restore default vertical stub so the repo stays clean.
    if !original_stub.is_empty() {
        let _ = fs::write(&generated_file, &original_stub);
    }

    pass2_result
}

/// Renders a vertical 9:16 (`1080x1920 @ 30fps`) MP4 (`ep_XX_9x16.mp4`) for TikTok / YouTube Shorts,
/// reusing the episode's already-generated audio WAV, `slide_timings`, `subtitles`, and metadata JSON.
pub async fn render_vertical_video_from_audio(
    settings: &AppSettings,
    plan_id: &str,
    episode: &Episode,
    script: &EpisodeScript,
    work_dir: &Path,
    wav_path: &Path,
    audio_duration_secs: f64,
    slide_timings: Option<&[TimedSlideCue]>,
    subtitles: Option<&[TimedSubtitleCue]>,
    metadata_json_path: Option<&Path>,
    active_skills: &[AiSkill],
    logger: &AppLogger,
) -> Result<PathBuf> {
    let out_base = if settings.output_dir.trim().is_empty() {
        PathBuf::from("output")
    } else {
        PathBuf::from(settings.output_dir.trim())
    };
    let plan_dir = out_base.join(plan_id);
    fs::create_dir_all(&plan_dir)
        .with_context(|| format!("Failed to create output dir '{}'", plan_dir.display()))?;

    let output_path = plan_dir.join(format!("ep_{:02}_9x16.mp4", episode.index));
    let abs_output = to_absolute_path(&output_path)?;
    let abs_work_dir = to_absolute_path(work_dir)?;
    fs::create_dir_all(&abs_work_dir)?;

    let vertical_skills = filter_skills_for_aspect(active_skills, true);

    let Some(remotion_dir) = find_remotion_template_dir() else {
        return Err(anyhow!(
            "Chưa tìm thấy remotion-template/node_modules để render video dọc 9:16."
        ));
    };

    let public_audio_dir = remotion_dir
        .join("public")
        .join("audio")
        .join("AutoEpisode");
    fs::create_dir_all(&public_audio_dir)?;
    let temp_wav_name = format!("ep_{:02}_9x16_{}.wav", episode.index, Uuid::new_v4().simple());
    let public_wav_path = public_audio_dir.join(&temp_wav_name);
    fs::copy(wav_path, &public_wav_path)?;

    let audio_rel_path = format!("audio/AutoEpisode/{temp_wav_name}");
    let props = build_remotion_episode_props(
        settings,
        episode,
        script,
        &audio_rel_path,
        audio_duration_secs,
        slide_timings,
        subtitles,
    );
    let props_path = abs_work_dir.join("remotion_props_9x16.json");
    fs::write(&props_path, serde_json::to_string_pretty(&props)?)?;

    if is_strict_agy_pass2_mode(settings) {
        let meta_path = metadata_json_path.ok_or_else(|| {
            anyhow!("Thiếu ep_XX_metadata.json cho Bước 2 agy CLI Remotion 9:16.")
        })?;
        retry_agy_pass2(
            AGY_PASS2_MAX_ATTEMPTS,
            AGY_PASS2_RETRY_DELAY,
            logger,
            |attempt| {
                let remotion_dir = remotion_dir.clone();
                let abs_output = abs_output.clone();
                let props_path = props_path.clone();
                let audio_rel_path = audio_rel_path.clone();
                let vertical_skills = vertical_skills.clone();
                async move {
                    logger.step(
                        "Video/AgyPass2-9x16",
                        format!(
                            "Bước 2 agy CLI Remotion 9:16 ({}) — lần thử {attempt}/{AGY_PASS2_MAX_ATTEMPTS}...",
                            REMOTION_VERTICAL_COMPOSITION_ID
                        ),
                    );
                    try_agy_pass2_vertical_and_render(
                        &remotion_dir,
                        settings,
                        episode,
                        meta_path,
                        &audio_rel_path,
                        audio_duration_secs,
                        &abs_output,
                        &props_path,
                        &vertical_skills,
                        logger,
                    )
                    .await
                }
            },
        )
        .await?;
    } else {
        logger.step(
            "Video/Remotion-9x16",
            format!(
                "Đang render video dọc 9:16 (1080x1920 @ 30fps) bằng Remotion ({}) cho Tập #{}...",
                REMOTION_VERTICAL_COMPOSITION_ID, episode.index
            ),
        );
        run_remotion_composition_render(
            &remotion_dir,
            REMOTION_VERTICAL_COMPOSITION_ID,
            &abs_output,
            &props_path,
        )
        .await?;
    }

    if !is_valid_rendered_mp4(&abs_output) {
        return Err(anyhow!(
            "Render video dọc 9:16 hoàn tất nhưng không tìm thấy file MP4 hợp lệ tại '{}'.",
            abs_output.display()
        ));
    }

    // Only delete temp public WAV after valid non-empty MP4 exists.
    let _ = fs::remove_file(&public_wav_path);

    logger.success(
        "Video/Remotion-9x16",
        format!(
            "Đã tạo xong video dọc 9:16 cho Tập #{} tại '{}'.",
            episode.index,
            output_path.display()
        ),
    );
    Ok(output_path)
}

fn to_absolute_path(path: &Path) -> Result<PathBuf> {
    if path.is_absolute() {
        Ok(path.to_path_buf())
    } else {
        Ok(std::env::current_dir()
            .context("Không thể xác định thư mục làm việc hiện tại")?
            .join(path))
    }
}

async fn run_npx_in_remotion(remotion_dir: &Path, args: &[String]) -> Result<std::process::Output> {
    let npx_bin = if cfg!(target_os = "windows") {
        "npx.cmd"
    } else {
        "npx"
    };
    let mut cmd = Command::new(npx_bin);
    cmd.current_dir(remotion_dir)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(target_os = "windows")]
    cmd.creation_flags(CREATE_NO_WINDOW);

    cmd.output()
        .await
        .with_context(|| format!("Không thể chạy '{npx_bin} {}'", args.join(" ")))
}

async fn run_remotion_composition_render(
    remotion_dir: &Path,
    composition_id: &str,
    abs_output: &Path,
    props_path: &Path,
) -> Result<()> {
    let args = build_remotion_render_args_for(composition_id, abs_output, props_path);
    let output = run_npx_in_remotion(remotion_dir, &args).await?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        let combined = if stderr.trim().is_empty() {
            stdout
        } else {
            stderr
        };
        let tail: String = combined
            .lines()
            .rev()
            .take(6)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect::<Vec<_>>()
            .join(" | ");
        return Err(anyhow!(
            "Remotion render ({composition_id}) thất bại: {tail}"
        ));
    }

    let file_size = fs::metadata(abs_output).map(|m| m.len()).unwrap_or(0);
    if file_size == 0 {
        return Err(anyhow!(
            "Remotion ({composition_id}) hoàn tất nhưng file đầu ra '{}' bị rỗng.",
            abs_output.display()
        ));
    }

    Ok(())
}

/// Returns `true` when Antigravity CLI Video Pass 2 is strictly enabled
/// (`GeminiBackend::Cli` + `cli_enable_video_pass == true`), meaning rendering
/// must use `GeneratedEpisodeVideo` with retries and MUST NOT fall back to
/// `AutoEpisodeVideo` or FFmpeg.
pub fn is_strict_agy_pass2_mode(settings: &AppSettings) -> bool {
    settings.gemini_backend == GeminiBackend::Cli && settings.cli_enable_video_pass
}

fn reset_generated_episode_stub(remotion_dir: &Path) -> Result<()> {
    let generated_tsx_path = remotion_dir.join(GENERATED_EPISODE_REL_PATH);
    if let Some(parent) = generated_tsx_path.parent() {
        fs::create_dir_all(parent).with_context(|| {
            format!(
                "Không thể tạo thư mục chứa GeneratedEpisode.tsx '{}'",
                parent.display()
            )
        })?;
    }
    fs::write(&generated_tsx_path, DEFAULT_GENERATED_EPISODE_STUB).with_context(|| {
        format!(
            "Không thể khôi phục '{}' về stub mặc định",
            generated_tsx_path.display()
        )
    })
}

async fn retry_agy_pass2<F, Fut>(
    max_attempts: usize,
    retry_delay: Duration,
    logger: &AppLogger,
    mut op: F,
) -> Result<()>
where
    F: FnMut(usize) -> Fut,
    Fut: std::future::Future<Output = Result<()>>,
{
    let attempts = max_attempts.max(1);
    let mut last_err: Option<anyhow::Error> = None;

    for attempt in 1..=attempts {
        logger.step(
            "Video/AgyPass2",
            format!(
                "Bước 2 agy CLI Remotion ({REMOTION_GENERATED_COMPOSITION_ID}) — lần thử {attempt}/{attempts}..."
            ),
        );

        match op(attempt).await {
            Ok(()) => return Ok(()),
            Err(err) => {
                if attempt < attempts {
                    logger.warn(
                        "Video/AgyPass2",
                        format!(
                            "Bước 2 agy CLI Remotion lần thử {attempt}/{attempts} thất bại ({err}). Chờ {}s rồi thử lại...",
                            retry_delay.as_secs()
                        ),
                    );
                    if !retry_delay.is_zero() {
                        tokio::time::sleep(retry_delay).await;
                    }
                }
                last_err = Some(err);
            }
        }
    }

    let final_err =
        last_err.unwrap_or_else(|| anyhow!("Lỗi không xác định ở Bước 2 agy CLI Remotion"));
    logger.error(
        "Video/AgyPass2",
        format!(
            "Bước 2 agy CLI Remotion thất bại sau {attempts} lần thử. Dừng render tập này (không fallback sang AutoEpisodeVideo)."
        ),
    );
    Err(anyhow!(
        "Bước 2 agy CLI Remotion thất bại sau {attempts} lần thử (không fallback sang AutoEpisodeVideo): {final_err}"
    ))
}

async fn try_agy_pass2_and_render(
    remotion_dir: &Path,
    settings: &AppSettings,
    episode: &Episode,
    metadata_json_path: &Path,
    audio_rel_path: &str,
    audio_duration_secs: f64,
    abs_output: &Path,
    props_path: &Path,
    logger: &AppLogger,
) -> Result<()> {
    // Ensure GeneratedEpisode.tsx starts from a clean default stub before every attempt.
    reset_generated_episode_stub(remotion_dir)?;

    let abs_metadata = to_absolute_path(metadata_json_path)?;
    let extra_dirs_buf: Vec<PathBuf> = abs_metadata
        .parent()
        .map(|p| vec![p.to_path_buf()])
        .unwrap_or_default();
    let extra_dirs: Vec<&Path> = extra_dirs_buf.iter().map(PathBuf::as_path).collect();

    let pass2_prompt =
        build_agy_video_pass2_prompt(settings, &abs_metadata, audio_rel_path, audio_duration_secs);

    let pass2_result: Result<()> = async {
        logger.step(
            "Video/AgyPass2",
            format!(
                "Bước 2: Đang gọi Antigravity CLI (agy) tự code cảnh Remotion 16:9 từ '{}' cho Tập #{}...",
                abs_metadata.display(),
                episode.index
            ),
        );

        let _summary = gemini::run_agy_cli_agent_task(
            settings,
            remotion_dir,
            &extra_dirs,
            &pass2_prompt,
            AGY_PASS2_TIMEOUT_SECS,
            logger,
        )
        .await?;

        logger.step(
            "Video/AgyPass2",
            "Đang kiểm tra TypeScript (npx tsc --noEmit) cho GeneratedEpisode.tsx...",
        );

        let tsc_args = vec!["tsc".to_string(), "--noEmit".to_string()];
        let tsc_out = run_npx_in_remotion(remotion_dir, &tsc_args).await?;
        if !tsc_out.status.success() {
            let stdout = String::from_utf8_lossy(&tsc_out.stdout);
            let stderr = String::from_utf8_lossy(&tsc_out.stderr);
            let combined = if stdout.trim().is_empty() {
                stderr
            } else {
                stdout
            };
            let tail: String = combined
                .lines()
                .take(8)
                .collect::<Vec<_>>()
                .join(" | ");
            return Err(anyhow!("Kiểm tra tsc --noEmit thất bại: {tail}"));
        }

        logger.step(
            "Video/Remotion",
            format!(
                "TypeScript hợp lệ (0 lỗi)! Đang render composition '{}' (1920x1080 @ 30fps) cho Tập #{}...",
                REMOTION_GENERATED_COMPOSITION_ID, episode.index
            ),
        );

        run_remotion_composition_render(
            remotion_dir,
            REMOTION_GENERATED_COMPOSITION_ID,
            abs_output,
            props_path,
        )
        .await?;

        Ok(())
    }
    .await;

    // Always restore GeneratedEpisode.tsx back to the clean default stub so the repo stays clean.
    if let Err(err) = reset_generated_episode_stub(remotion_dir) {
        logger.warn("Video/AgyPass2", format!("{err}"));
    }

    pass2_result
}

async fn try_render_with_remotion(
    remotion_dir: &Path,
    settings: &AppSettings,
    episode: &Episode,
    script: &EpisodeScript,
    work_dir: &Path,
    wav_path: &Path,
    audio_duration_secs: f64,
    slide_timings: Option<&[TimedSlideCue]>,
    subtitles: Option<&[TimedSubtitleCue]>,
    metadata_json_path: Option<&Path>,
    output_path: &Path,
    logger: &AppLogger,
) -> Result<()> {
    if is_strict_agy_pass2_mode(settings) && metadata_json_path.is_none() {
        let msg = "Bước 2 agy CLI Remotion yêu cầu ep_XX_metadata.json nhưng không tìm thấy file metadata. Dừng render tập này (không fallback sang AutoEpisodeVideo).";
        logger.error("Video/AgyPass2", msg);
        return Err(anyhow!("{msg}"));
    }

    let abs_output = to_absolute_path(output_path)?;
    let abs_work_dir = to_absolute_path(work_dir)?;
    fs::create_dir_all(&abs_work_dir)?;

    // Copy the episode WAV into remotion-template/public/audio/AutoEpisode/ so staticFile() can serve it.
    let public_audio_dir = remotion_dir
        .join("public")
        .join("audio")
        .join("AutoEpisode");
    fs::create_dir_all(&public_audio_dir).with_context(|| {
        format!(
            "Không thể tạo thư mục audio tạm cho Remotion '{}'",
            public_audio_dir.display()
        )
    })?;
    let temp_wav_name = format!("ep_{:02}_{}.wav", episode.index, Uuid::new_v4().simple());
    let public_wav_path = public_audio_dir.join(&temp_wav_name);
    fs::copy(wav_path, &public_wav_path).with_context(|| {
        format!(
            "Không thể sao chép audio WAV sang '{}'",
            public_wav_path.display()
        )
    })?;

    let audio_rel_path = format!("audio/AutoEpisode/{temp_wav_name}");
    let props = build_remotion_episode_props(
        settings,
        episode,
        script,
        &audio_rel_path,
        audio_duration_secs,
        slide_timings,
        subtitles,
    );
    let props_path = abs_work_dir.join("remotion_props.json");
    let props_json =
        serde_json::to_string_pretty(&props).context("Không thể serialize Remotion props JSON")?;
    fs::write(&props_path, props_json).with_context(|| {
        format!(
            "Không thể ghi file Remotion props '{}'",
            props_path.display()
        )
    })?;

    let render_res: Result<&'static str> = async {
        // Pass 2: When Antigravity CLI (agy) + Video Pass 2 is enabled, let agy generate
        // a bespoke 16:9 Remotion scene from ep_XX_metadata.json and verify with tsc --noEmit.
        // Retries up to AGY_PASS2_MAX_ATTEMPTS times and NEVER falls back to AutoEpisodeVideo.
        if is_strict_agy_pass2_mode(settings) {
            let meta_path = metadata_json_path.ok_or_else(|| {
                let msg = "Bước 2 agy CLI Remotion yêu cầu ep_XX_metadata.json nhưng không tìm thấy file metadata. Dừng render tập này (không fallback sang AutoEpisodeVideo).";
                logger.error("Video/AgyPass2", msg);
                anyhow!("{msg}")
            })?;

            retry_agy_pass2(
                AGY_PASS2_MAX_ATTEMPTS,
                AGY_PASS2_RETRY_DELAY,
                logger,
                |_attempt| async {
                    try_agy_pass2_and_render(
                        remotion_dir,
                        settings,
                        episode,
                        meta_path,
                        &audio_rel_path,
                        audio_duration_secs,
                        &abs_output,
                        &props_path,
                        logger,
                    )
                    .await
                },
            )
            .await?;

            return Ok(REMOTION_GENERATED_COMPOSITION_ID);
        }

        logger.step(
            "Video/Remotion",
            format!(
                "Đang render video 16:9 (1920x1080 @ 30fps) bằng Remotion ({}) cho Tập #{}...",
                REMOTION_COMPOSITION_ID, episode.index
            ),
        );

        run_remotion_composition_render(
            remotion_dir,
            REMOTION_COMPOSITION_ID,
            &abs_output,
            &props_path,
        )
        .await?;

        Ok(REMOTION_COMPOSITION_ID)
    }
    .await;

    let used_composition = render_res?;

    if !is_valid_rendered_mp4(&abs_output) {
        return Err(anyhow!(
            "Remotion hoàn tất nhưng không tìm thấy file MP4 hợp lệ tại '{}'. Giữ nguyên file WAV tạm để kiểm tra.",
            abs_output.display()
        ));
    }

    // Only clean up the temporary WAV copied into remotion-template/public/
    // AFTER the final MP4 is verified to exist and be non-empty.
    let _ = fs::remove_file(&public_wav_path);

    let file_size = fs::metadata(&abs_output).map(|m| m.len()).unwrap_or(0);
    let size_label = if file_size >= 1024 * 1024 {
        format!("{:.2} MB", file_size as f64 / (1024.0 * 1024.0))
    } else {
        format!("{:.1} KB", file_size as f64 / 1024.0)
    };

    logger.success(
        "Video/Remotion",
        format!(
            "Render Remotion 1920x1080 ({used_composition}) hoàn tất Tập #{}: '{}' ({size_label}).",
            episode.index,
            output_path.display()
        ),
    );

    Ok(())
}

/// Returns `true` iff `rendered_mp4` exists as a regular file with size > 0 bytes.
pub fn is_valid_rendered_mp4(rendered_mp4: &Path) -> bool {
    rendered_mp4.is_file()
        && fs::metadata(rendered_mp4)
            .map(|m| m.len() > 0)
            .unwrap_or(false)
}

/// Cleans up temporary episode artifacts (`work_dir` and optionally matching episode WAVs in
/// `remotion-template/public/audio/AutoEpisode`) ONLY AFTER `rendered_mp4` is verified to exist
/// and be non-empty (`> 0` bytes).
///
/// Returns `true` if cleanup ran, or `false` if `rendered_mp4` was missing/empty (leaving all
/// temporary artifacts intact for inspection/retry).
pub fn cleanup_episode_temp_artifacts(
    work_dir: &Path,
    rendered_mp4: &Path,
    remotion_public_audio_dir: Option<&Path>,
    episode_index: usize,
) -> bool {
    if !is_valid_rendered_mp4(rendered_mp4) {
        return false;
    }

    if let Some(audio_dir) = remotion_public_audio_dir {
        if audio_dir.is_dir() {
            let prefix = format!("ep_{episode_index:02}_");
            if let Ok(entries) = fs::read_dir(audio_dir) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    if !path.is_file() {
                        continue;
                    }
                    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                        continue;
                    };
                    if name.starts_with(&prefix) && name.ends_with(".wav") {
                        let _ = fs::remove_file(&path);
                    }
                }
            }
        }
    }

    if work_dir.exists() {
        let _ = fs::remove_dir_all(work_dir);
    }

    true
}

/// Verifies `rendered_mp4` exists and is non-empty before deleting `work_dir`, logging a concise
/// summary. Keeps `work_dir` intact if the MP4 is missing or empty.
pub fn cleanup_work_dir_after_mp4(
    work_dir: &Path,
    rendered_mp4: &Path,
    logger: &AppLogger,
) -> bool {
    if !cleanup_episode_temp_artifacts(work_dir, rendered_mp4, None, 0) {
        logger.warn(
            "Video/Cleanup",
            format!(
                "Giữ nguyên thư mục tạm '{}' vì chưa có file MP4 hợp lệ tại '{}'.",
                work_dir.display(),
                rendered_mp4.display()
            ),
        );
        return false;
    }

    logger.info(
        "Video/Cleanup",
        format!(
            "Đã dọn thư mục tạm '{}' sau khi xác nhận video MP4 hợp lệ.",
            work_dir.display()
        ),
    );
    true
}

/// Escapes a filesystem path for use inside an FFmpeg filtergraph option value
/// (e.g. `textfile=...` or `fontfile=...`) on Windows and Unix.
pub fn escape_ffmpeg_filter_path(path: &Path) -> String {
    let normalized = path.to_string_lossy().replace('\\', "/");
    normalized
        .replace(':', "\\:")
        .replace('\'', "\\'")
        .replace(',', "\\,")
        .replace(';', "\\;")
}

/// Word-wraps UTF-8 text to fit cleanly inside 720p video slide bounds.
pub fn wrap_text(text: &str, max_chars: usize) -> String {
    let limit = max_chars.max(12);
    let mut out_lines = Vec::new();

    for raw_line in text.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            out_lines.push(String::new());
            continue;
        }

        let mut current = String::new();
        let mut current_len = 0usize;

        for word in trimmed.split_whitespace() {
            let word_len = word.chars().count();
            if current_len == 0 {
                current.push_str(word);
                current_len = word_len;
            } else if current_len + 1 + word_len <= limit {
                current.push(' ');
                current.push_str(word);
                current_len += 1 + word_len;
            } else {
                out_lines.push(current);
                current = word.to_string();
                current_len = word_len;
            }
        }

        if !current.is_empty() {
            out_lines.push(current);
        }
    }

    out_lines.join("\n")
}

/// Reads the duration in seconds of a standard PCM WAV file by parsing its RIFF chunks.
pub fn read_wav_duration_secs(wav_path: &Path) -> Option<f64> {
    let bytes = fs::read(wav_path).ok()?;
    if bytes.len() < 44 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return None;
    }

    let mut pos = 12usize;
    let mut byte_rate: Option<u32> = None;
    let mut data_size: Option<u32> = None;

    while pos + 8 <= bytes.len() {
        let chunk_id = &bytes[pos..pos + 4];
        let chunk_size = u32::from_le_bytes([
            bytes[pos + 4],
            bytes[pos + 5],
            bytes[pos + 6],
            bytes[pos + 7],
        ]);
        let data_start = pos + 8;

        if chunk_id == b"fmt " && data_start + 12 <= bytes.len() {
            byte_rate = Some(u32::from_le_bytes([
                bytes[data_start + 8],
                bytes[data_start + 9],
                bytes[data_start + 10],
                bytes[data_start + 11],
            ]));
        } else if chunk_id == b"data" {
            data_size = Some(chunk_size);
        }

        if let (Some(br), Some(ds)) = (byte_rate, data_size) {
            if br > 0 {
                return Some(ds as f64 / br as f64);
            }
            return None;
        }

        // Chunks are word-aligned (padded to even size)
        let advance = 8usize.saturating_add(chunk_size as usize);
        let padded = if advance % 2 == 1 {
            advance + 1
        } else {
            advance
        };
        if padded == 0 {
            break;
        }
        pos = pos.saturating_add(padded);
    }

    None
}

fn resolve_ffmpeg_bin(settings: &AppSettings) -> String {
    let bin = settings.ffmpeg_path.trim();
    if bin.is_empty() {
        "ffmpeg".to_string()
    } else {
        bin.to_string()
    }
}

fn find_ui_font_path() -> Option<PathBuf> {
    let candidates = [
        "C:\\Windows\\Fonts\\segoeui.ttf",
        "C:\\Windows\\Fonts\\arial.ttf",
        "C:\\Windows\\Fonts\\tahoma.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    ];
    candidates.iter().map(PathBuf::from).find(|p| p.exists())
}

fn find_mono_font_path() -> Option<PathBuf> {
    let candidates = [
        "C:\\Windows\\Fonts\\consola.ttf",
        "C:\\Windows\\Fonts\\lucon.ttf",
        "C:\\Windows\\Fonts\\cour.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
    ];
    candidates
        .iter()
        .map(PathBuf::from)
        .find(|p| p.exists())
        .or_else(find_ui_font_path)
}

const CIT_VOICE_MAX_CHUNK_CHARS: usize = 1200;

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(default)]
pub struct CitHealthResponse {
    pub status: String,
    pub engine: String,
    pub sample_rate: Option<u32>,
    pub device: String,
    pub message: String,
    pub languages: Vec<serde_json::Value>,
}

/// Raw sentence-level subtitle cue returned by CIT Voice Studio 1.0.8's
/// `POST /api/tts/generate-with-subtitles`.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct CitRawCue {
    pub start: f64,
    pub end: f64,
    pub text: String,
}

/// JSON response from CIT Voice Studio 1.0.8's `POST /api/tts/generate-with-subtitles`.
#[derive(Debug, Clone, Deserialize, Default)]
#[serde(default)]
pub struct CitSubtitlesResponse {
    pub audio_base64: String,
    pub format: Option<String>,
    pub sample_rate: Option<u32>,
    pub duration_seconds: Option<f64>,
    pub cues: Vec<CitRawCue>,
}

/// Checks whether the active CIT Voice Studio engine reported by `GET /health` supports Vietnamese.
///
/// Per CIT Voice Studio 1.0.8:
/// - VieNeu (Vietnamese-native) leaves `languages` empty -> `true`.
/// - Multilingual models like Supertonic 3 include `"vi"` (as string or `{"code":"vi",...}`) -> `true`.
/// - Non-Vietnamese models like Kokoro-82M return non-empty `languages` without `"vi"` -> `false`.
pub fn cit_health_supports_vietnamese(health: &CitHealthResponse) -> bool {
    if health.languages.is_empty() {
        return true;
    }
    health.languages.iter().any(|entry| {
        let code = match entry {
            serde_json::Value::String(s) => Some(s.as_str()),
            serde_json::Value::Object(map) => map.get("code").and_then(|v| v.as_str()),
            _ => None,
        };
        code.map(|c| {
            let trimmed = c.trim();
            trimmed.eq_ignore_ascii_case("vi")
                || trimmed.to_ascii_lowercase().starts_with("vi-")
                || trimmed.to_ascii_lowercase().starts_with("vi_")
        })
        .unwrap_or(false)
    })
}

fn resolve_valid_sample_rate(sample_rate: Option<u32>) -> Option<u32> {
    sample_rate.filter(|&sr| (8_000..=192_000).contains(&sr))
}

fn read_wav_pcm_format(bytes: &[u8]) -> Option<(u16, u16, u32, u16)> {
    if bytes.len() < 44 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return None;
    }
    let mut pos = 12usize;
    while pos + 8 <= bytes.len() {
        let chunk_id = &bytes[pos..pos + 4];
        let chunk_size = u32::from_le_bytes([
            bytes[pos + 4],
            bytes[pos + 5],
            bytes[pos + 6],
            bytes[pos + 7],
        ]);
        let data_start = pos + 8;
        if chunk_id == b"fmt " && data_start + 16 <= bytes.len() {
            let audio_format = u16::from_le_bytes([bytes[data_start], bytes[data_start + 1]]);
            let channels = u16::from_le_bytes([bytes[data_start + 2], bytes[data_start + 3]]);
            let sample_rate = u32::from_le_bytes([
                bytes[data_start + 4],
                bytes[data_start + 5],
                bytes[data_start + 6],
                bytes[data_start + 7],
            ]);
            let bits_per_sample =
                u16::from_le_bytes([bytes[data_start + 14], bytes[data_start + 15]]);
            return Some((audio_format, channels, sample_rate, bits_per_sample));
        }
        let advance = 8usize.saturating_add(chunk_size as usize);
        let padded = if advance % 2 == 1 {
            advance + 1
        } else {
            advance
        };
        if padded == 0 {
            break;
        }
        pos = pos.saturating_add(padded);
    }
    None
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(default)]
struct CitVoiceApiItem {
    id: String,
    name: String,
    description: String,
}

/// Normalizes the CIT Voice Studio base URL (trims whitespace and trailing slashes).
/// Falls back to `http://127.0.0.1:8001` when empty.
pub fn normalize_cit_voice_base_url(raw: &str) -> String {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        DEFAULT_CIT_VOICE_URL.to_string()
    } else {
        trimmed.to_string()
    }
}

/// Builds a full CIT Voice Studio endpoint URL for a given API path (e.g. `"/health"`, `"/api/tts/generate"`).
pub fn build_cit_voice_endpoint(base_url: &str, path: &str) -> String {
    let base = normalize_cit_voice_base_url(base_url);
    let suffix = path.trim_start_matches('/');
    format!("{base}/{suffix}")
}

/// Sanitizes `tts_voice` for CIT Voice Studio:
/// - Empty / whitespace -> `None` (lets CIT Voice Studio use the active model's default voice).
/// - Legacy Edge-TTS Neural voice IDs (e.g. `vi-VN-HoaiMyNeural`) -> `None` so upgrading users don't hit HTTP 400.
pub fn sanitize_cit_voice_id(raw_voice: &str) -> Option<String> {
    let trimmed = raw_voice.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.contains('-') && trimmed.ends_with("Neural") {
        return None;
    }
    Some(trimmed.to_string())
}

/// Builds the JSON request body for `POST /api/tts/generate` on CIT Voice Studio.
pub fn build_cit_voice_generate_payload(
    text: &str,
    voice_id: Option<&str>,
    speed: f32,
) -> serde_json::Value {
    let clamped_speed = if speed.is_finite() {
        speed.clamp(0.5, 2.0)
    } else {
        1.0
    };
    let mut obj = serde_json::Map::new();
    obj.insert(
        "text".to_string(),
        serde_json::Value::String(text.to_string()),
    );
    obj.insert(
        "speed".to_string(),
        serde_json::json!((clamped_speed * 100.0).round() / 100.0),
    );
    obj.insert("temperature".to_string(), serde_json::json!(0.8));
    obj.insert(
        "format".to_string(),
        serde_json::Value::String("wav".to_string()),
    );
    obj.insert(
        "use_pronunciation_dict".to_string(),
        serde_json::Value::Bool(true),
    );
    if let Some(vid) = voice_id.map(str::trim).filter(|s| !s.is_empty()) {
        obj.insert(
            "voice_id".to_string(),
            serde_json::Value::String(vid.to_string()),
        );
    }
    serde_json::Value::Object(obj)
}

/// Splits long Vietnamese narration text cleanly along paragraph/sentence boundaries
/// so each TTS chunk stays within `max_chars` (falling back to word boundaries for very long sentences).
pub fn split_narration_for_tts(text: &str, max_chars: usize) -> Vec<String> {
    let limit = max_chars.max(80);
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    if trimmed.chars().count() <= limit {
        return vec![trimmed.to_string()];
    }

    // First break into sentence-like segments across newlines and punctuation.
    let mut sentences: Vec<String> = Vec::new();
    for para in trimmed.split('\n') {
        let p = para.trim();
        if p.is_empty() {
            continue;
        }
        let mut current = String::new();
        for ch in p.chars() {
            current.push(ch);
            if matches!(ch, '.' | '!' | '?' | '…') {
                let seg = current.trim().to_string();
                if !seg.is_empty() {
                    sentences.push(seg);
                }
                current.clear();
            }
        }
        let rem = current.trim().to_string();
        if !rem.is_empty() {
            sentences.push(rem);
        }
    }

    let mut chunks: Vec<String> = Vec::new();
    let mut buffer = String::new();
    let mut buffer_len = 0usize;

    for sentence in sentences {
        let sent_len = sentence.chars().count();
        if sent_len > limit {
            if !buffer.is_empty() {
                chunks.push(std::mem::take(&mut buffer));
                buffer_len = 0;
            }
            // Split oversized sentence on whitespace boundaries.
            let mut word_buf = String::new();
            let mut word_buf_len = 0usize;
            for word in sentence.split_whitespace() {
                let wlen = word.chars().count();
                if word_buf_len == 0 {
                    word_buf.push_str(word);
                    word_buf_len = wlen;
                } else if word_buf_len + 1 + wlen <= limit {
                    word_buf.push(' ');
                    word_buf.push_str(word);
                    word_buf_len += 1 + wlen;
                } else {
                    chunks.push(std::mem::take(&mut word_buf));
                    word_buf.push_str(word);
                    word_buf_len = wlen;
                }
            }
            if !word_buf.is_empty() {
                chunks.push(word_buf);
            }
        } else if buffer_len == 0 {
            buffer = sentence;
            buffer_len = sent_len;
        } else if buffer_len + 1 + sent_len <= limit {
            buffer.push(' ');
            buffer.push_str(&sentence);
            buffer_len += 1 + sent_len;
        } else {
            chunks.push(std::mem::take(&mut buffer));
            buffer = sentence;
            buffer_len = sent_len;
        }
    }

    if !buffer.is_empty() {
        chunks.push(buffer);
    }

    chunks
}

fn is_riff_wav_bytes(bytes: &[u8]) -> bool {
    bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WAVE"
}

fn parse_cit_voices_json(raw: &str) -> Vec<CitVoiceInfo> {
    let items: Vec<CitVoiceApiItem> = serde_json::from_str(raw).unwrap_or_default();
    items
        .into_iter()
        .filter_map(|item| {
            let id = if !item.id.trim().is_empty() {
                item.id.trim().to_string()
            } else if !item.name.trim().is_empty() {
                item.name.trim().to_string()
            } else {
                return None;
            };
            let name = if item.name.trim().is_empty() {
                id.clone()
            } else {
                item.name.trim().to_string()
            };
            Some(CitVoiceInfo {
                id,
                name,
                description: item.description.trim().to_string(),
            })
        })
        .collect()
}

/// Tests connectivity to a local CIT Voice Studio server (`GET /health` + `GET /voices`)
/// and returns a human-readable summary plus the discovered voice list.
pub async fn test_cit_voice_connection(
    base_url: &str,
    logger: &AppLogger,
) -> Result<(String, Vec<CitVoiceInfo>)> {
    let normalized = normalize_cit_voice_base_url(base_url);
    let health_url = build_cit_voice_endpoint(&normalized, "/health");
    let voices_url = build_cit_voice_endpoint(&normalized, "/voices");

    logger.step(
        "Video/TTS",
        format!("Đang kiểm tra kết nối CIT Voice Studio tại {health_url}..."),
    );

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(8))
        .build()
        .context("Không thể khởi tạo HTTP client cho CIT Voice Studio")?;

    let health_res = client.get(&health_url).send().await.with_context(|| {
        format!(
            "Không thể kết nối CIT Voice Studio tại {normalized}. Hãy đảm bảo ứng dụng CIT Voice Studio đang chạy."
        )
    })?;

    let status = health_res.status();
    let health_body = health_res.text().await.unwrap_or_default();
    if !status.is_success() {
        return Err(anyhow!(
            "CIT Voice Studio /health trả về HTTP {}: {}",
            status.as_u16(),
            health_body.trim().chars().take(200).collect::<String>()
        ));
    }

    let health: CitHealthResponse = serde_json::from_str(&health_body).unwrap_or_default();
    if !health.status.trim().is_empty() && !health.status.trim().eq_ignore_ascii_case("ok") {
        let detail = if health.message.trim().is_empty() {
            format!("status={}", health.status.trim())
        } else {
            health.message.trim().to_string()
        };
        return Err(anyhow!(
            "CIT Voice Studio đang tải mô hình hoặc chưa sẵn sàng ({detail}). Vui lòng chờ mô hình tải xong rồi thử lại."
        ));
    }

    let mut voices = Vec::new();
    match client.get(&voices_url).send().await {
        Ok(resp) if resp.status().is_success() => {
            if let Ok(body) = resp.text().await {
                voices = parse_cit_voices_json(&body);
            }
        }
        Ok(resp) => {
            logger.warn(
                "Video/TTS",
                format!(
                    "CIT Voice Studio /voices trả về HTTP {} (vẫn có thể dùng giọng mặc định).",
                    resp.status().as_u16()
                ),
            );
        }
        Err(err) => {
            logger.warn(
                "Video/TTS",
                format!("Không thể tải danh sách giọng từ /voices: {err}"),
            );
        }
    }

    let engine_name = if health.engine.trim().is_empty() {
        "CIT Voice Studio".to_string()
    } else {
        health.engine.trim().to_string()
    };
    let sr_part = health
        .sample_rate
        .map(|sr| format!(" @ {} Hz", sr))
        .unwrap_or_default();
    let device_part = if health.device.trim().is_empty() {
        String::new()
    } else {
        format!(" ({})", health.device.trim())
    };
    let vi_warn = if !cit_health_supports_vietnamese(&health) {
        logger.warn(
            "Video/TTS",
            format!(
                "Mô hình hiện tại trên CIT Voice Studio ({engine_name}) không hỗ trợ tiếng Việt. Hãy chuyển về VieNeu-TTS v3 Turbo trước khi tạo video."
            ),
        );
        " [Cảnh báo: model không hỗ trợ tiếng Việt — hãy chuyển sang VieNeu-TTS v3 Turbo]"
    } else {
        ""
    };
    let summary = format!(
        "Kết nối CIT Voice Studio thành công: {engine_name}{sr_part}{device_part} — {} giọng đọc khả dụng.{vi_warn}",
        voices.len()
    );

    logger.success("Video/TTS", &summary);
    Ok((summary, voices))
}

/// Splits Vietnamese/English text into clean sentences across newlines and `.`, `!`, `?`, `…`,
/// preserving decimal numbers (e.g. `3.5`, `127.0.0.1`) without false splits.
fn split_into_sentences(text: &str) -> Vec<String> {
    let mut sentences: Vec<String> = Vec::new();
    for para in text.trim().split('\n') {
        let p = para.trim();
        if p.is_empty() {
            continue;
        }
        let chars: Vec<char> = p.chars().collect();
        let mut current = String::new();
        for (idx, &ch) in chars.iter().enumerate() {
            current.push(ch);
            let is_decimal_dot = ch == '.'
                && idx > 0
                && idx + 1 < chars.len()
                && chars[idx - 1].is_ascii_digit()
                && chars[idx + 1].is_ascii_digit();
            if matches!(ch, '.' | '!' | '?' | '…') && !is_decimal_dot {
                let seg = current.trim().to_string();
                if !seg.is_empty() {
                    sentences.push(seg);
                }
                current.clear();
            }
        }
        let rem = current.trim().to_string();
        if !rem.is_empty() {
            sentences.push(rem);
        }
    }
    sentences
}

/// Distributes `narration` sentences across `slides` in exact order proportional to each slide's
/// content weight (`heading` + `bullets` character count), guaranteeing every slide gets at least
/// 1 sentence when `sentences.len() >= slides.len()` and never dropping any sentence.
pub fn allocate_narration_to_slides(narration: &str, slides: &[SlideSpec]) -> Vec<String> {
    let sentences = split_into_sentences(narration);
    if slides.is_empty() {
        return if sentences.is_empty() {
            Vec::new()
        } else {
            vec![sentences.join(" ")]
        };
    }

    let k = slides.len();
    if sentences.is_empty() {
        return vec![String::new(); k];
    }
    if k == 1 {
        return vec![sentences.join(" ")];
    }

    let n = sentences.len();
    if n < k {
        let mut out = vec![String::new(); k];
        for (i, s) in sentences.into_iter().enumerate() {
            out[i] = s;
        }
        return out;
    }

    // Content weight per slide (heading + bullets length, with a floor so sparse slides still get fair share).
    let weights: Vec<f64> = slides
        .iter()
        .map(|s| {
            let heading_len = s.heading.trim().chars().count();
            let bullets_len: usize = s.bullets.iter().map(|b| b.trim().chars().count()).sum();
            (heading_len + bullets_len).max(20) as f64
        })
        .collect();
    let total_weight: f64 = weights.iter().sum::<f64>().max(1.0);

    // Guarantee 1 sentence per slide, then allocate remaining sentences via largest-remainder method.
    let remaining = n - k;
    let mut counts = vec![1usize; k];
    if remaining > 0 {
        let mut remainders: Vec<(usize, f64)> = Vec::with_capacity(k);
        let mut assigned_extra = 0usize;
        for (i, &w) in weights.iter().enumerate() {
            let exact = (remaining as f64) * (w / total_weight);
            let floor = exact.floor() as usize;
            counts[i] += floor;
            assigned_extra += floor;
            remainders.push((i, exact - floor as f64));
        }
        remainders.sort_by(|a, b| {
            b.1.partial_cmp(&a.1)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.0.cmp(&b.0))
        });
        for &(idx, _) in remainders
            .iter()
            .take(remaining.saturating_sub(assigned_extra))
        {
            counts[idx] += 1;
        }
    }

    let mut out = Vec::with_capacity(k);
    let mut cursor = 0usize;
    for count in counts {
        let end = (cursor + count).min(n);
        out.push(sentences[cursor..end].join(" "));
        cursor = end;
    }
    out
}

/// Dual narration pair resolved for a single slide:
/// - `display_text`: clean Vietnamese text with proper technical spelling (`C++`, `Rust`, `SQL`)
///   for subtitles (`subtitles[]` / `.srt`) and on-screen display.
/// - `tts_text`: Vietnamese phonetic narration (`Xi cộng cộng`, `Rớt`, `ét kiu eo`) sent to
///   CIT Voice Studio for audio synthesis.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedSlideNarration {
    pub display_text: String,
    pub tts_text: String,
}

/// Resolves dual `(display_text, tts_text)` narration pairs for each slide.
///
/// - When at least one slide provides `slide.narration` or `slide.tts_narration`:
///   - `display_text` = `slide.narration.trim()` if non-empty, else `slide.tts_narration.trim()`
///     if non-empty, else `slide.heading.trim()`.
///   - `tts_text` = `slide.tts_narration.trim()` if non-empty, else `display_text`.
/// - When NO slide has either field (legacy episodes), falls back cleanly to
///   `allocate_narration_to_slides(narration_script, slides)` and uses the same text for both
///   `display_text` and `tts_text`.
pub fn resolve_slide_narrations(
    narration_script: &str,
    slides: &[SlideSpec],
) -> Vec<ResolvedSlideNarration> {
    if slides.is_empty() {
        return allocate_narration_to_slides(narration_script, slides)
            .into_iter()
            .map(|text| ResolvedSlideNarration {
                display_text: text.clone(),
                tts_text: text,
            })
            .collect();
    }

    let has_per_slide_narration = slides
        .iter()
        .any(|s| !s.narration.trim().is_empty() || !s.tts_narration.trim().is_empty());
    if has_per_slide_narration {
        return slides
            .iter()
            .map(|s| {
                let nar = s.narration.trim();
                let tts = s.tts_narration.trim();
                let display_text = if !nar.is_empty() {
                    nar.to_string()
                } else if !tts.is_empty() {
                    tts.to_string()
                } else {
                    s.heading.trim().to_string()
                };
                let tts_text = if !tts.is_empty() {
                    tts.to_string()
                } else {
                    display_text.clone()
                };
                ResolvedSlideNarration {
                    display_text,
                    tts_text,
                }
            })
            .collect();
    }

    allocate_narration_to_slides(narration_script, slides)
        .into_iter()
        .map(|text| ResolvedSlideNarration {
            display_text: text.clone(),
            tts_text: text,
        })
        .collect()
}

/// Resolves exact per-slide display narration segments for slides.
///
/// Delegates to [`resolve_slide_narrations`] and returns each slide's `display_text`.
pub fn resolve_narration_segments_for_slides(
    narration_script: &str,
    slides: &[SlideSpec],
) -> Vec<String> {
    resolve_slide_narrations(narration_script, slides)
        .into_iter()
        .map(|r| r.display_text)
        .collect()
}

fn ends_with_sentence_punct(s: &str) -> bool {
    s.trim_end()
        .chars()
        .last()
        .map(|c| matches!(c, '.' | '!' | '?' | '…'))
        .unwrap_or(false)
}

/// Remaps per-slide subtitle cues measured by CIT Voice Studio from phonetic `tts_narration`
/// back onto clean `display_text` (e.g. `C++`, `Rust`, `SQL`), preserving EVERY cue's exact
/// `start_secs` and `end_secs` while splitting `display_text` strictly on word boundaries
/// proportional to each cue's character weight (falling back to duration if cue texts are empty).
pub fn remap_cues_to_display_text(
    tts_cues: &[TimedSubtitleCue],
    display_text: &str,
) -> Vec<TimedSubtitleCue> {
    if tts_cues.is_empty() {
        return Vec::new();
    }
    let display_clean = display_text.trim();
    if display_clean.is_empty() {
        return tts_cues.to_vec();
    }

    let display_words: Vec<&str> = display_clean.split_whitespace().collect();
    if display_words.is_empty() {
        return tts_cues.to_vec();
    }

    // If normalized words already match `display_text` verbatim, keep CIT's cue boundaries as-is.
    let tts_words: Vec<&str> = tts_cues
        .iter()
        .flat_map(|c| c.text.split_whitespace())
        .collect();
    if tts_words == display_words {
        return tts_cues.to_vec();
    }

    if tts_cues.len() == 1 {
        return vec![TimedSubtitleCue {
            start_secs: tts_cues[0].start_secs,
            end_secs: tts_cues[0].end_secs,
            text: display_words.join(" "),
        }];
    }

    let char_weights: Vec<f64> = tts_cues
        .iter()
        .map(|c| c.text.trim().chars().count() as f64)
        .collect();
    let total_char_weight: f64 = char_weights.iter().sum();
    let weights: Vec<f64> = if total_char_weight > 0.0 {
        char_weights
    } else {
        tts_cues
            .iter()
            .map(|c| (c.end_secs - c.start_secs).max(0.05))
            .collect()
    };
    let total_weight: f64 = weights.iter().sum::<f64>().max(1e-6);

    let mut cum_display_chars = Vec::with_capacity(display_words.len() + 1);
    cum_display_chars.push(0.0_f64);
    for (idx, word) in display_words.iter().enumerate() {
        let prev = *cum_display_chars.last().unwrap();
        let added = word.chars().count() as f64 + if idx > 0 { 1.0 } else { 0.0 };
        cum_display_chars.push(prev + added);
    }
    let total_display_chars = *cum_display_chars.last().unwrap_or(&0.0);

    let n = tts_cues.len();
    let mut result = Vec::with_capacity(n);
    let mut word_cursor = 0usize;
    let mut cum_weight = 0.0_f64;

    for (i, cue) in tts_cues.iter().enumerate() {
        cum_weight += weights[i];
        let text = if i + 1 == n {
            if word_cursor < display_words.len() {
                display_words[word_cursor..].join(" ")
            } else {
                String::new()
            }
        } else if word_cursor >= display_words.len() {
            String::new()
        } else {
            let remaining_after = n - 1 - i;
            let remaining_words = display_words.len() - word_cursor;
            let end_idx = if remaining_words <= remaining_after {
                word_cursor + 1
            } else {
                let min_end = word_cursor + 1;
                let max_end = display_words.len() - remaining_after;
                let target_chars = (cum_weight / total_weight) * total_display_chars;

                let mut best_idx = min_end;
                let mut best_dist = f64::INFINITY;
                for k in min_end..=max_end {
                    let dist = (cum_display_chars[k] - target_chars).abs();
                    if dist < best_dist {
                        best_dist = dist;
                        best_idx = k;
                    }
                }

                if ends_with_sentence_punct(&cue.text) {
                    let snap_tolerance = (total_display_chars * 0.25).max(12.0);
                    let mut best_punct_idx: Option<usize> = None;
                    let mut best_punct_dist = f64::INFINITY;
                    for k in min_end..=max_end {
                        if ends_with_sentence_punct(display_words[k - 1]) {
                            let dist = (cum_display_chars[k] - target_chars).abs();
                            if dist <= snap_tolerance && dist < best_punct_dist {
                                best_punct_dist = dist;
                                best_punct_idx = Some(k);
                            }
                        }
                    }
                    if let Some(pidx) = best_punct_idx {
                        best_idx = pidx;
                    }
                }

                best_idx
            };

            let chunk = display_words[word_cursor..end_idx].join(" ");
            word_cursor = end_idx;
            chunk
        };

        result.push(TimedSubtitleCue {
            start_secs: cue.start_secs,
            end_secs: cue.end_secs,
            text,
        });
    }

    result
}

/// Breaks a single slide's spoken segment into clean single-line subtitle chunks (<= 8 words).
fn split_slide_text_into_subtitle_chunks(text: &str) -> Vec<String> {
    const MAX_SUBTITLE_WORDS: usize = 8;
    let words: Vec<&str> = text.split_whitespace().collect();
    if words.is_empty() {
        return Vec::new();
    }
    let mut chunks = Vec::new();
    let mut current: Vec<&str> = Vec::new();
    for (i, &word) in words.iter().enumerate() {
        current.push(word);
        let next_starts_digit = words
            .get(i + 1)
            .and_then(|w| w.chars().next())
            .map(|c| c.is_ascii_digit())
            .unwrap_or(false);
        if next_starts_digit {
            continue;
        }
        let ends_punct = word
            .chars()
            .last()
            .map(|c| matches!(c, ',' | '.' | '?' | '!' | ':' | ';' | '…'))
            .unwrap_or(false);
        if current.len() >= MAX_SUBTITLE_WORDS || (current.len() >= 4 && ends_punct) {
            chunks.push(current.join(" "));
            current.clear();
        }
    }
    if !current.is_empty() {
        chunks.push(current.join(" "));
    }
    chunks
}

/// Computes exact cumulative `TimedSlideCue`s and `TimedSubtitleCue`s from measured per-slide
/// WAV durations, real sentence-level `CitRawCue`s returned by CIT Voice Studio 1.0.8's
/// `/api/tts/generate-with-subtitles`, and a fixed inter-slide pause (`gap_secs`, e.g. `0.35`).
///
/// For any slide where `slide_raw_cues[i]` is non-empty, every real CIT cue is shifted by
/// `slide.start_secs` and clamped safely to `[slide.start_secs, slide.start_secs + speech_dur]`.
/// If `slide_raw_cues[i]` is empty (e.g. older CIT version fallback), falls back to proportional
/// word-chunk timing bounded strictly inside `[slide.start_secs, slide.start_secs + speech_dur]`.
pub fn build_timed_cues_from_cit_cues(
    slide_segments: &[String],
    slide_durations: &[f64],
    slide_raw_cues: &[Vec<CitRawCue>],
    gap_secs: f64,
) -> (Vec<TimedSlideCue>, Vec<TimedSubtitleCue>, f64) {
    let n = slide_segments.len().min(slide_durations.len());
    let gap = gap_secs.max(0.0);
    let mut slide_timings = Vec::with_capacity(n);
    let mut subtitles = Vec::new();
    let mut cursor = 0.0_f64;

    for i in 0..n {
        let speech_dur = slide_durations[i].max(0.1);
        let start_secs = cursor;
        let speech_end = start_secs + speech_dur;
        let is_last = i + 1 == n;
        let slot_end = if is_last {
            speech_end
        } else {
            speech_end + gap
        };

        slide_timings.push(TimedSlideCue {
            slide_index: i,
            start_secs,
            end_secs: slot_end,
            duration_secs: slot_end - start_secs,
        });

        let raw_cues = slide_raw_cues.get(i).map(Vec::as_slice).unwrap_or(&[]);
        let mut slide_cues = Vec::new();

        for raw in raw_cues {
            let clean_text = raw.text.trim();
            if clean_text.is_empty() {
                continue;
            }
            let raw_start = if raw.start.is_finite() && raw.start > 0.0 {
                raw.start
            } else {
                0.0
            };
            let raw_end = if raw.end.is_finite() && raw.end > raw_start {
                raw.end
            } else {
                raw_start + 0.05
            };
            let mut cue_start = (start_secs + raw_start).clamp(start_secs, speech_end);
            let mut cue_end = (start_secs + raw_end).clamp(cue_start, speech_end);
            if cue_end <= cue_start {
                cue_start = (speech_end - 0.05).max(start_secs);
                cue_end = speech_end;
            }
            slide_cues.push(TimedSubtitleCue {
                start_secs: cue_start,
                end_secs: cue_end,
                text: clean_text.to_string(),
            });
        }

        if !slide_cues.is_empty() {
            subtitles.extend(remap_cues_to_display_text(&slide_cues, &slide_segments[i]));
        } else {
            let chunks = split_slide_text_into_subtitle_chunks(&slide_segments[i]);
            if !chunks.is_empty() {
                let total_chars: f64 = chunks
                    .iter()
                    .map(|c| c.chars().count().max(1) as f64)
                    .sum::<f64>()
                    .max(1.0);
                let mut sub_cursor = start_secs;
                let last_idx = chunks.len() - 1;
                for (ci, chunk) in chunks.into_iter().enumerate() {
                    let weight = chunk.chars().count().max(1) as f64;
                    let cue_end = if ci == last_idx {
                        speech_end
                    } else {
                        (sub_cursor + speech_dur * (weight / total_chars)).min(speech_end)
                    };
                    subtitles.push(TimedSubtitleCue {
                        start_secs: sub_cursor,
                        end_secs: cue_end.max(sub_cursor + 0.05),
                        text: chunk,
                    });
                    sub_cursor = cue_end;
                }
            }
        }

        cursor = slot_end;
    }

    (slide_timings, subtitles, cursor)
}

/// Computes exact cumulative `TimedSlideCue`s and per-slide bounded `TimedSubtitleCue`s from
/// measured per-slide WAV durations and a fixed inter-slide pause (`gap_secs`, e.g. `0.35`).
///
/// Each slide's subtitles stay strictly inside `[slide.start_secs, slide.start_secs + speech_dur]`,
/// so subtitles never drift across slide boundaries and hide cleanly during inter-slide pauses.
pub fn build_timed_cues_from_durations(
    slide_segments: &[String],
    slide_durations: &[f64],
    gap_secs: f64,
) -> (Vec<TimedSlideCue>, Vec<TimedSubtitleCue>, f64) {
    build_timed_cues_from_cit_cues(slide_segments, slide_durations, &[], gap_secs)
}

/// Writes a valid PCM16 silent WAV file with exact sample rate and channel count so inter-slide
/// pauses concatenate seamlessly with normalized CIT Voice Studio WAV segments.
fn write_silence_wav(
    path: &Path,
    duration_secs: f64,
    sample_rate: u32,
    channels: u16,
) -> Result<()> {
    let num_frames = (duration_secs.max(0.01) * sample_rate as f64).round() as u32;
    let bits_per_sample: u16 = 16;
    let block_align = channels * (bits_per_sample / 8);
    let byte_rate = sample_rate * block_align as u32;
    let data_size = num_frames.saturating_mul(block_align as u32);
    let riff_size = 36u32.saturating_add(data_size);

    let mut buf = Vec::with_capacity(44 + data_size as usize);
    buf.extend_from_slice(b"RIFF");
    buf.extend_from_slice(&riff_size.to_le_bytes());
    buf.extend_from_slice(b"WAVE");
    buf.extend_from_slice(b"fmt ");
    buf.extend_from_slice(&16u32.to_le_bytes());
    buf.extend_from_slice(&1u16.to_le_bytes()); // PCM
    buf.extend_from_slice(&channels.to_le_bytes());
    buf.extend_from_slice(&sample_rate.to_le_bytes());
    buf.extend_from_slice(&byte_rate.to_le_bytes());
    buf.extend_from_slice(&block_align.to_le_bytes());
    buf.extend_from_slice(&bits_per_sample.to_le_bytes());
    buf.extend_from_slice(b"data");
    buf.extend_from_slice(&data_size.to_le_bytes());
    buf.resize(44 + data_size as usize, 0u8);

    fs::write(path, &buf)
        .with_context(|| format!("Không thể ghi file WAV khoảng lặng '{}'", path.display()))?;
    Ok(())
}

async fn normalize_audio_to_uniform_wav(
    ffmpeg_bin: &str,
    input_path: &Path,
    output_wav: &Path,
    sample_rate: u32,
) -> Result<()> {
    let mut cmd = Command::new(ffmpeg_bin);
    cmd.args(["-y", "-i"])
        .arg(input_path)
        .args([
            "-ar",
            &sample_rate.to_string(),
            "-ac",
            &UNIFORM_WAV_CHANNELS.to_string(),
            "-c:a",
            "pcm_s16le",
        ])
        .arg(output_wav)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(target_os = "windows")]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let status = cmd
        .output()
        .await
        .with_context(|| format!("Không thể chạy FFmpeg ('{ffmpeg_bin}') để chuẩn hóa WAV"))?;

    if !status.status.success() {
        let stderr = String::from_utf8_lossy(&status.stderr);
        return Err(anyhow!(
            "FFmpeg chuẩn hóa audio sang PCM WAV {sample_rate}Hz thất bại: {}",
            stderr.trim().chars().take(240).collect::<String>()
        ));
    }
    Ok(())
}

async fn concat_wav_chunks_ffmpeg(
    ffmpeg_bin: &str,
    work_dir: &Path,
    list_filename: &str,
    chunk_paths: &[PathBuf],
    output_wav: &Path,
    sample_rate: u32,
) -> Result<()> {
    let list_path = work_dir.join(list_filename);
    let mut list_content = String::new();
    for p in chunk_paths {
        let abs = to_absolute_path(p)?;
        let escaped = abs
            .to_string_lossy()
            .replace('\\', "/")
            .replace('\'', "'\\''");
        list_content.push_str(&format!("file '{escaped}'\n"));
    }
    fs::write(&list_path, list_content).with_context(|| {
        format!(
            "Không thể ghi danh sách ghép audio '{}'",
            list_path.display()
        )
    })?;

    let mut cmd = Command::new(ffmpeg_bin);
    cmd.args(["-y", "-f", "concat", "-safe", "0", "-i"])
        .arg(&list_path)
        .args([
            "-ar",
            &sample_rate.to_string(),
            "-ac",
            &UNIFORM_WAV_CHANNELS.to_string(),
            "-c:a",
            "pcm_s16le",
        ])
        .arg(output_wav)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(target_os = "windows")]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let status = cmd
        .output()
        .await
        .with_context(|| format!("Không thể chạy FFmpeg ('{ffmpeg_bin}') để ghép các đoạn WAV"))?;

    if !status.status.success() {
        let stderr = String::from_utf8_lossy(&status.stderr);
        return Err(anyhow!(
            "FFmpeg ghép audio WAV thất bại: {}",
            stderr.trim().chars().take(240).collect::<String>()
        ));
    }
    Ok(())
}

async fn write_or_normalize_wav_bytes(
    ffmpeg_bin: &str,
    work_dir: &Path,
    raw_prefix: &str,
    bytes: &[u8],
    target_wav: &Path,
    target_sample_rate: u32,
) -> Result<()> {
    if is_riff_wav_bytes(bytes) {
        if let Some((audio_fmt, channels, sr, bps)) = read_wav_pcm_format(bytes) {
            if audio_fmt == 1
                && channels == UNIFORM_WAV_CHANNELS
                && sr == target_sample_rate
                && bps == 16
            {
                fs::write(target_wav, bytes).with_context(|| {
                    format!("Không thể ghi file WAV '{}'", target_wav.display())
                })?;
                return Ok(());
            }
        }
    }

    let raw_ext = if is_riff_wav_bytes(bytes) {
        "raw.wav"
    } else {
        "raw.audio"
    };
    let raw_path = work_dir.join(format!("{raw_prefix}.{raw_ext}"));
    fs::write(&raw_path, bytes)
        .with_context(|| format!("Không thể ghi file audio tạm '{}'", raw_path.display()))?;

    normalize_audio_to_uniform_wav(ffmpeg_bin, &raw_path, target_wav, target_sample_rate).await?;
    Ok(())
}

/// Fallback synthesis via legacy `POST /api/tts/generate` when CIT Voice Studio returns 404
/// for `/api/tts/generate-with-subtitles`.
async fn synthesize_cit_voice_segment_legacy(
    tts_client: &reqwest::Client,
    generate_url: &str,
    ffmpeg_bin: &str,
    work_dir: &Path,
    segment_prefix: &str,
    text: &str,
    voice_opt: &mut Option<String>,
    speed: f32,
    sample_rate: u32,
    out_wav: &Path,
    logger: &AppLogger,
) -> Result<f64> {
    let chunks = split_narration_for_tts(text, CIT_VOICE_MAX_CHUNK_CHARS);
    if chunks.is_empty() {
        return Err(anyhow!(
            "Nội dung lời thoại đoạn trống, không thể gọi CIT Voice Studio."
        ));
    }

    let mut chunk_wav_paths: Vec<PathBuf> = Vec::with_capacity(chunks.len());

    for (idx, chunk) in chunks.iter().enumerate() {
        let mut last_err: Option<anyhow::Error> = None;
        let mut audio_bytes: Option<Vec<u8>> = None;

        for attempt in 1..=3 {
            let payload = build_cit_voice_generate_payload(chunk, voice_opt.as_deref(), speed);
            match tts_client.post(generate_url).json(&payload).send().await {
                Ok(resp) => {
                    let status = resp.status();
                    if status.is_success() {
                        let bytes = resp
                            .bytes()
                            .await
                            .context("Lỗi đọc dữ liệu audio từ CIT Voice Studio")?;
                        if bytes.is_empty() {
                            last_err = Some(anyhow!("CIT Voice Studio trả về audio rỗng."));
                        } else {
                            audio_bytes = Some(bytes.to_vec());
                            break;
                        }
                    } else if status.as_u16() == 400 && voice_opt.is_some() {
                        let body = resp.text().await.unwrap_or_default();
                        logger.warn(
                            "Video/TTS",
                            format!(
                                "CIT Voice Studio không nhận giọng '{}' ({}). Thử lại bằng giọng mặc định của mô hình...",
                                voice_opt.as_deref().unwrap_or(""),
                                body.trim().chars().take(120).collect::<String>()
                            ),
                        );
                        *voice_opt = None;
                        continue;
                    } else if status.as_u16() == 503 && attempt < 3 {
                        logger.warn(
                            "Video/TTS",
                            format!(
                                "CIT Voice Studio đang tải mô hình (HTTP 503), thử lại lần {}/3 sau 3 giây...",
                                attempt + 1
                            ),
                        );
                        tokio::time::sleep(Duration::from_secs(3)).await;
                    } else {
                        let body = resp.text().await.unwrap_or_default();
                        return Err(anyhow!(
                            "CIT Voice Studio (/api/tts/generate) trả về HTTP {}: {}",
                            status.as_u16(),
                            body.trim().chars().take(200).collect::<String>()
                        ));
                    }
                }
                Err(err) => {
                    last_err = Some(anyhow!("Lỗi gọi CIT Voice Studio: {err}"));
                    if attempt < 3 {
                        tokio::time::sleep(Duration::from_secs(2)).await;
                    }
                }
            }
        }

        let bytes = audio_bytes.ok_or_else(|| {
            last_err.unwrap_or_else(|| anyhow!("Không nhận được audio từ CIT Voice Studio."))
        })?;

        let target_chunk_wav = if chunks.len() == 1 {
            out_wav.to_path_buf()
        } else {
            work_dir.join(format!("{segment_prefix}_chunk_{idx:03}_norm.wav"))
        };

        write_or_normalize_wav_bytes(
            ffmpeg_bin,
            work_dir,
            &format!("{segment_prefix}_chunk_{idx:03}"),
            &bytes,
            &target_chunk_wav,
            sample_rate,
        )
        .await?;
        chunk_wav_paths.push(target_chunk_wav);
    }

    if chunk_wav_paths.len() > 1 {
        let list_name = format!("{segment_prefix}_concat.txt");
        concat_wav_chunks_ffmpeg(
            ffmpeg_bin,
            work_dir,
            &list_name,
            &chunk_wav_paths,
            out_wav,
            sample_rate,
        )
        .await?;
    }

    let size = fs::metadata(out_wav).map(|m| m.len()).unwrap_or(0);
    if size <= 1024 {
        return Err(anyhow!(
            "CIT Voice Studio tạo file WAV không hợp lệ ({size} bytes) cho đoạn '{segment_prefix}'."
        ));
    }

    read_wav_duration_secs(out_wav).ok_or_else(|| {
        anyhow!(
            "Không thể đo thời lượng WAV cho đoạn '{segment_prefix}' tại '{}'.",
            out_wav.display()
        )
    })
}

/// Synthesizes a single slide's text via CIT Voice Studio 1.0.8's
/// `POST /api/tts/generate-with-subtitles`, returning `(wav_path, actual_duration_secs, cues)`.
///
/// - If a slide's narration exceeds `CIT_VOICE_MAX_CHUNK_CHARS` (1200 chars), synthesizes chunks
///   sequentially and shifts each chunk's real `cues` by its cumulative measured WAV offset.
/// - Handles HTTP 400 (retry with default voice) and HTTP 503 (retry while model loads).
/// - Falls back to `POST /api/tts/generate` ONLY when `/api/tts/generate-with-subtitles` returns
///   HTTP 404 Not Found (older CIT Voice Studio server).
async fn synthesize_segment_with_subtitles(
    tts_client: &reqwest::Client,
    subtitles_url: &str,
    legacy_generate_url: &str,
    subtitles_endpoint_supported: &mut bool,
    ffmpeg_bin: &str,
    work_dir: &Path,
    segment_prefix: &str,
    text: &str,
    voice_opt: &mut Option<String>,
    speed: f32,
    target_sample_rate: &mut Option<u32>,
    out_wav: &Path,
    logger: &AppLogger,
) -> Result<(PathBuf, f64, Vec<CitRawCue>)> {
    if !*subtitles_endpoint_supported {
        let sr = target_sample_rate.unwrap_or(DEFAULT_WAV_SAMPLE_RATE);
        let dur = synthesize_cit_voice_segment_legacy(
            tts_client,
            legacy_generate_url,
            ffmpeg_bin,
            work_dir,
            segment_prefix,
            text,
            voice_opt,
            speed,
            sr,
            out_wav,
            logger,
        )
        .await?;
        return Ok((out_wav.to_path_buf(), dur, Vec::new()));
    }

    let chunks = split_narration_for_tts(text, CIT_VOICE_MAX_CHUNK_CHARS);
    if chunks.is_empty() {
        return Err(anyhow!(
            "Nội dung lời thoại đoạn trống, không thể gọi CIT Voice Studio."
        ));
    }

    let mut chunk_wav_paths: Vec<PathBuf> = Vec::with_capacity(chunks.len());
    let mut combined_cues: Vec<CitRawCue> = Vec::new();
    let mut cumulative_offset_secs = 0.0_f64;

    for (idx, chunk) in chunks.iter().enumerate() {
        let mut last_err: Option<anyhow::Error> = None;
        let mut parsed_resp: Option<CitSubtitlesResponse> = None;
        let mut got_404 = false;

        for attempt in 1..=3 {
            let payload = build_cit_voice_generate_payload(chunk, voice_opt.as_deref(), speed);
            match tts_client.post(subtitles_url).json(&payload).send().await {
                Ok(resp) => {
                    let status = resp.status();
                    if status.is_success() {
                        let body = resp
                            .text()
                            .await
                            .context("Lỗi đọc phản hồi JSON từ CIT Voice Studio (/api/tts/generate-with-subtitles)")?;
                        match serde_json::from_str::<CitSubtitlesResponse>(&body) {
                            Ok(parsed) if !parsed.audio_base64.trim().is_empty() => {
                                parsed_resp = Some(parsed);
                                break;
                            }
                            Ok(_) => {
                                last_err = Some(anyhow!(
                                    "CIT Voice Studio (/api/tts/generate-with-subtitles) trả về audio_base64 rỗng."
                                ));
                            }
                            Err(err) => {
                                last_err = Some(anyhow!(
                                    "Không thể phân tích JSON từ /api/tts/generate-with-subtitles: {err}"
                                ));
                            }
                        }
                    } else if status.as_u16() == 404 {
                        got_404 = true;
                        break;
                    } else if status.as_u16() == 400 && voice_opt.is_some() {
                        let body = resp.text().await.unwrap_or_default();
                        logger.warn(
                            "Video/TTS",
                            format!(
                                "CIT Voice Studio không nhận giọng '{}' ({}). Thử lại bằng giọng mặc định của mô hình...",
                                voice_opt.as_deref().unwrap_or(""),
                                body.trim().chars().take(120).collect::<String>()
                            ),
                        );
                        *voice_opt = None;
                        continue;
                    } else if status.as_u16() == 503 && attempt < 3 {
                        logger.warn(
                            "Video/TTS",
                            format!(
                                "CIT Voice Studio đang tải mô hình (HTTP 503), thử lại lần {}/3 sau 3 giây...",
                                attempt + 1
                            ),
                        );
                        tokio::time::sleep(Duration::from_secs(3)).await;
                    } else {
                        let body = resp.text().await.unwrap_or_default();
                        return Err(anyhow!(
                            "CIT Voice Studio (/api/tts/generate-with-subtitles) trả về HTTP {}: {}",
                            status.as_u16(),
                            body.trim().chars().take(200).collect::<String>()
                        ));
                    }
                }
                Err(err) => {
                    last_err = Some(anyhow!("Lỗi gọi CIT Voice Studio: {err}"));
                    if attempt < 3 {
                        tokio::time::sleep(Duration::from_secs(2)).await;
                    }
                }
            }
        }

        if got_404 {
            *subtitles_endpoint_supported = false;
            logger.warn(
                "Video/TTS",
                "CIT Voice Studio phiên bản cũ không có /api/tts/generate-with-subtitles (HTTP 404). Tự động chuyển về /api/tts/generate...",
            );
            let sr = target_sample_rate.unwrap_or(DEFAULT_WAV_SAMPLE_RATE);
            let legacy_prefix = format!("{segment_prefix}_legacy");
            let dur = synthesize_cit_voice_segment_legacy(
                tts_client,
                legacy_generate_url,
                ffmpeg_bin,
                work_dir,
                &legacy_prefix,
                text,
                voice_opt,
                speed,
                sr,
                out_wav,
                logger,
            )
            .await?;
            return Ok((out_wav.to_path_buf(), dur, Vec::new()));
        }

        let sub_resp = parsed_resp.ok_or_else(|| {
            last_err
                .unwrap_or_else(|| anyhow!("Không nhận được audio & phụ đề từ CIT Voice Studio."))
        })?;

        if target_sample_rate.is_none() {
            if let Some(sr) = resolve_valid_sample_rate(sub_resp.sample_rate) {
                *target_sample_rate = Some(sr);
            }
        }
        let effective_sr = target_sample_rate.unwrap_or(DEFAULT_WAV_SAMPLE_RATE);

        let decoded_bytes = base64::engine::general_purpose::STANDARD
            .decode(sub_resp.audio_base64.trim())
            .context("Không thể giải mã audio_base64 từ CIT Voice Studio")?;
        if decoded_bytes.is_empty() {
            return Err(anyhow!(
                "CIT Voice Studio trả về dữ liệu audio giải mã rỗng cho đoạn '{segment_prefix}'."
            ));
        }

        let target_chunk_wav = if chunks.len() == 1 {
            out_wav.to_path_buf()
        } else {
            work_dir.join(format!("{segment_prefix}_chunk_{idx:03}_norm.wav"))
        };

        write_or_normalize_wav_bytes(
            ffmpeg_bin,
            work_dir,
            &format!("{segment_prefix}_chunk_{idx:03}"),
            &decoded_bytes,
            &target_chunk_wav,
            effective_sr,
        )
        .await?;

        let chunk_dur = read_wav_duration_secs(&target_chunk_wav)
            .or_else(|| {
                sub_resp
                    .duration_seconds
                    .filter(|d| d.is_finite() && *d > 0.0)
            })
            .ok_or_else(|| {
                anyhow!(
                    "Không thể đo thời lượng WAV cho đoạn '{segment_prefix}' chunk #{} tại '{}'.",
                    idx + 1,
                    target_chunk_wav.display()
                )
            })?;

        let chunk_end_offset = cumulative_offset_secs + chunk_dur;
        for cue in sub_resp.cues {
            let trimmed = cue.text.trim();
            if trimmed.is_empty() {
                continue;
            }
            let raw_start = if cue.start.is_finite() && cue.start > 0.0 {
                cue.start
            } else {
                0.0
            };
            let raw_end = if cue.end.is_finite() && cue.end > raw_start {
                cue.end
            } else {
                raw_start + 0.05
            };
            let shifted_start = (cumulative_offset_secs + raw_start)
                .clamp(cumulative_offset_secs, chunk_end_offset);
            let shifted_end =
                (cumulative_offset_secs + raw_end).clamp(shifted_start, chunk_end_offset);
            combined_cues.push(CitRawCue {
                start: shifted_start,
                end: shifted_end,
                text: trimmed.to_string(),
            });
        }

        cumulative_offset_secs = chunk_end_offset;
        chunk_wav_paths.push(target_chunk_wav);
    }

    if chunk_wav_paths.len() > 1 {
        let effective_sr = target_sample_rate.unwrap_or(DEFAULT_WAV_SAMPLE_RATE);
        let list_name = format!("{segment_prefix}_concat.txt");
        concat_wav_chunks_ffmpeg(
            ffmpeg_bin,
            work_dir,
            &list_name,
            &chunk_wav_paths,
            out_wav,
            effective_sr,
        )
        .await?;
    }

    let size = fs::metadata(out_wav).map(|m| m.len()).unwrap_or(0);
    if size <= 1024 {
        return Err(anyhow!(
            "CIT Voice Studio tạo file WAV không hợp lệ ({size} bytes) cho đoạn '{segment_prefix}'."
        ));
    }

    let actual_duration_secs = read_wav_duration_secs(out_wav).ok_or_else(|| {
        anyhow!(
            "Không thể đo thời lượng WAV cho đoạn '{segment_prefix}' tại '{}'.",
            out_wav.display()
        )
    })?;

    Ok((out_wav.to_path_buf(), actual_duration_secs, combined_cues))
}

/// Synthesizes narration audio EXCLUSIVELY via local CIT Voice Studio, segment-by-segment per slide
/// using `POST /api/tts/generate-with-subtitles` (with automatic HTTP 404 fallback to
/// `/api/tts/generate`), measures each slide's exact WAV duration, inserts crisp `0.35s` inter-slide
/// pauses, and returns true sentence-measured `TimedSlideCue` and `TimedSubtitleCue` timelines.
///
/// Outcome of TTS synthesis when run with pause/cancel support.
#[derive(Debug, Clone)]
pub enum TtsSynthesisOutcome {
    Completed(TtsSynthesisResult),
    Paused {
        completed_slides: usize,
        total_slides: usize,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CachedSlideAudioMeta {
    duration_secs: f64,
    sample_rate: Option<u32>,
    cues: Vec<CitRawCue>,
}

/// Persistent per-episode TTS audio cache directory (`output/<plan_id>/.tts_cache/ep_XX`).
/// Preserved across pauses and across 16:9 / 9:16 renders so unchanged slides never re-synthesize.
pub fn episode_tts_cache_dir(
    settings: &AppSettings,
    plan_id: &str,
    episode_index: usize,
) -> PathBuf {
    let base = if settings.output_dir.trim().is_empty() {
        PathBuf::from("output")
    } else {
        PathBuf::from(settings.output_dir.trim())
    };
    base.join(plan_id)
        .join(".tts_cache")
        .join(format!("ep_{:02}", episode_index))
}

/// Removes the persistent per-episode TTS cache directory (e.g. after episode is Published).
pub fn clear_episode_tts_cache(settings: &AppSettings, plan_id: &str, episode_index: usize) {
    let dir = episode_tts_cache_dir(settings, plan_id, episode_index);
    if dir.exists() {
        let _ = fs::remove_dir_all(&dir);
    }
}

/// Computes a deterministic 16-hex-char cache key for a slide's TTS parameters.
pub fn slide_tts_cache_key(text_to_speak: &str, voice: Option<&str>, speed: f32) -> String {
    let mut hasher = Sha256::new();
    hasher.update(voice.unwrap_or("").trim().as_bytes());
    hasher.update(b"|");
    hasher.update(format!("{:.2}", speed.clamp(0.5, 2.0)).as_bytes());
    hasher.update(b"|");
    hasher.update(text_to_speak.trim().as_bytes());
    let digest = hasher.finalize();
    digest[..8]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>()
}

fn try_load_cached_slide(
    cache_dir: &Path,
    slide_idx: usize,
    cache_key: &str,
    dest_wav: &Path,
) -> Option<CachedSlideAudioMeta> {
    let cached_wav = cache_dir.join(format!("slide_{slide_idx:02}_{cache_key}.wav"));
    let cached_meta = cache_dir.join(format!("slide_{slide_idx:02}_{cache_key}.json"));
    if !cached_wav.is_file() || !cached_meta.is_file() {
        return None;
    }
    let wav_len = fs::metadata(&cached_wav).map(|m| m.len()).unwrap_or(0);
    if wav_len <= 44 {
        return None;
    }
    let raw_json = fs::read_to_string(&cached_meta).ok()?;
    let meta: CachedSlideAudioMeta = serde_json::from_str(&raw_json).ok()?;
    fs::copy(&cached_wav, dest_wav).ok()?;
    Some(meta)
}

fn save_cached_slide(
    cache_dir: &Path,
    slide_idx: usize,
    cache_key: &str,
    src_wav: &Path,
    meta: &CachedSlideAudioMeta,
) {
    if fs::create_dir_all(cache_dir).is_err() {
        return;
    }
    let prefix = format!("slide_{slide_idx:02}_");
    let keep_wav = format!("{prefix}{cache_key}.wav");
    let keep_json = format!("{prefix}{cache_key}.json");
    if let Ok(entries) = fs::read_dir(cache_dir) {
        for entry in entries.flatten() {
            if let Some(name) = entry.file_name().to_str() {
                if name.starts_with(&prefix) && name != keep_wav && name != keep_json {
                    let _ = fs::remove_file(entry.path());
                }
            }
        }
    }
    let dst_wav = cache_dir.join(&keep_wav);
    let dst_json = cache_dir.join(&keep_json);
    if fs::copy(src_wav, &dst_wav).is_ok() {
        if let Ok(serialized) = serde_json::to_string(meta) {
            let _ = fs::write(&dst_json, serialized.as_bytes());
        }
    }
}

/// NEVER falls back to Windows SAPI or silent audio: if CIT Voice Studio is unreachable, still
/// loading, or running a non-Vietnamese model (e.g. Kokoro), returns an actionable Vietnamese error.
pub async fn generate_tts_audio(
    settings: &AppSettings,
    narration_script: &str,
    slides: &[SlideSpec],
    work_dir: &Path,
    wav_path: &Path,
    logger: &AppLogger,
) -> Result<TtsSynthesisResult> {
    match generate_tts_audio_with_cache(
        settings,
        narration_script,
        slides,
        work_dir,
        wav_path,
        None,
        None,
        logger,
    )
    .await?
    {
        TtsSynthesisOutcome::Completed(res) => Ok(res),
        TtsSynthesisOutcome::Paused { .. } => Err(anyhow!("Tổng hợp giọng đọc đã bị tạm dừng.")),
    }
}

/// Synthesizes per-slide TTS audio with optional persistent SHA-256 slide caching and
/// per-slide cancellation support (`cancel_flag`).
pub async fn generate_tts_audio_with_cache(
    settings: &AppSettings,
    narration_script: &str,
    slides: &[SlideSpec],
    work_dir: &Path,
    wav_path: &Path,
    cache_dir: Option<&Path>,
    cancel_flag: Option<&AtomicBool>,
    logger: &AppLogger,
) -> Result<TtsSynthesisOutcome> {
    fs::create_dir_all(work_dir)
        .with_context(|| format!("Failed to create TTS work dir '{}'", work_dir.display()))?;

    let resolved_narrations = resolve_slide_narrations(narration_script, slides);
    let has_per_slide_narration = slides
        .iter()
        .any(|s| !s.narration.trim().is_empty() || !s.tts_narration.trim().is_empty());
    let has_dual_tts = slides.iter().any(|s| !s.tts_narration.trim().is_empty());
    let has_any_spoken = resolved_narrations
        .iter()
        .any(|r| !r.tts_text.trim().is_empty());
    let clean_text = if !narration_script.trim().is_empty() {
        narration_script.trim().to_string()
    } else if has_any_spoken {
        resolved_narrations
            .iter()
            .map(|r| r.display_text.trim())
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" ")
    } else {
        String::new()
    };
    if clean_text.is_empty() {
        return Err(anyhow!(
            "Nội dung lời thoại (narration_script) trống — không thể tổng hợp giọng đọc qua CIT Voice Studio."
        ));
    }

    let text_path = work_dir.join("narration.txt");
    fs::write(&text_path, clean_text.as_bytes()).with_context(|| {
        format!(
            "Failed to write narration text to '{}'",
            text_path.display()
        )
    })?;

    let base_url = normalize_cit_voice_base_url(&settings.cit_voice_url);
    let health_url = build_cit_voice_endpoint(&base_url, "/health");
    let subtitles_url = build_cit_voice_endpoint(&base_url, "/api/tts/generate-with-subtitles");
    let generate_url = build_cit_voice_endpoint(&base_url, "/api/tts/generate");

    let mut voice_opt = sanitize_cit_voice_id(&settings.tts_voice);
    if voice_opt.is_none() && !settings.tts_voice.trim().is_empty() {
        logger.info(
            "Video/TTS",
            format!(
                "Giọng '{}' là định dạng cũ, CIT Voice Studio sẽ dùng giọng mặc định của mô hình đang chạy.",
                settings.tts_voice.trim()
            ),
        );
    }

    let effective_narrations: Vec<ResolvedSlideNarration> = if resolved_narrations.is_empty() {
        vec![ResolvedSlideNarration {
            display_text: clean_text.clone(),
            tts_text: clean_text.clone(),
        }]
    } else {
        resolved_narrations
    };
    let segment_count = effective_narrations.len();

    // Pre-check whether ALL spoken slides are already cached on disk so we can skip the
    // CIT Voice /health probe completely when re-rendering another format (e.g. 9:16 after 16:9).
    let all_slides_cached = cache_dir.is_some_and(|cdir| {
        effective_narrations.iter().enumerate().all(|(i, seg)| {
            let trimmed_tts = seg.tts_text.trim();
            let trimmed_display = seg.display_text.trim();
            let text_to_speak = if !trimmed_tts.is_empty() {
                trimmed_tts
            } else if !trimmed_display.is_empty() {
                trimmed_display
            } else {
                slides.get(i).map(|s| s.heading.trim()).unwrap_or("")
            };
            if text_to_speak.is_empty() {
                return true;
            }
            let key = slide_tts_cache_key(text_to_speak, voice_opt.as_deref(), settings.tts_speed);
            let w = cdir.join(format!("slide_{i:02}_{key}.wav"));
            let j = cdir.join(format!("slide_{i:02}_{key}.json"));
            w.is_file() && j.is_file() && fs::metadata(&w).map(|m| m.len() > 44).unwrap_or(false)
        })
    });

    let mut target_sample_rate: Option<u32> = None;
    if !all_slides_cached {
        // Strict health check: CIT Voice Studio MUST be running locally with a Vietnamese-capable model.
        let probe_client = reqwest::Client::builder()
            .timeout(Duration::from_secs(5))
            .build()
            .context("Không thể tạo HTTP client kiểm tra CIT Voice Studio")?;
        let health_res = probe_client.get(&health_url).send().await.map_err(|err| {
            anyhow!(
                "CIT Voice Studio chưa chạy tại {base_url}. Vui lòng mở ứng dụng CIT Voice Studio local trước khi tạo video. (Chi tiết: {err})"
            )
        })?;
        let health_status = health_res.status();
        let health_body = health_res.text().await.unwrap_or_default();
        if !health_status.is_success() {
            return Err(anyhow!(
                "CIT Voice Studio tại {base_url} chưa sẵn sàng (/health HTTP {}: {}). Vui lòng kiểm tra ứng dụng CIT Voice Studio local trước khi tạo video.",
                health_status.as_u16(),
                health_body.trim().chars().take(160).collect::<String>()
            ));
        }

        let health: CitHealthResponse = serde_json::from_str(&health_body).unwrap_or_default();
        if !health.status.trim().is_empty() && !health.status.trim().eq_ignore_ascii_case("ok") {
            let detail = if health.message.trim().is_empty() {
                format!("status={}", health.status.trim())
            } else {
                health.message.trim().to_string()
            };
            return Err(anyhow!(
                "CIT Voice Studio đang tải mô hình và chưa sẵn sàng ({detail}). Vui lòng chờ mô hình tải xong rồi thử lại."
            ));
        }
        if !cit_health_supports_vietnamese(&health) {
            let active_engine = if health.engine.trim().is_empty() {
                "model hiện tại".to_string()
            } else {
                health.engine.trim().to_string()
            };
            return Err(anyhow!(
                "CIT Voice Studio đang chạy mô hình '{active_engine}' không hỗ trợ tiếng Việt. Vui lòng mở CIT Voice Studio và chuyển lại sang VieNeu-TTS v3 Turbo trước khi tạo video!"
            ));
        }

        target_sample_rate = resolve_valid_sample_rate(health.sample_rate);
    }

    let tts_client = reqwest::Client::builder()
        .timeout(Duration::from_secs(180))
        .build()
        .context("Không thể tạo HTTP client cho CIT Voice Studio TTS")?;
    let ffmpeg_bin = resolve_ffmpeg_bin(settings);

    let alignment_mode = if has_dual_tts {
        "1:1 song song (tts_narration -> CIT, narration -> phụ đề)"
    } else if has_per_slide_narration {
        "1:1 theo slide.narration"
    } else {
        "tách tự động dự phòng (legacy)"
    };

    if all_slides_cached {
        logger.success(
            "Video/TTS",
            format!(
                "Tái sử dụng 100% cache giọng đọc đã tạo trước đó ({segment_count}/{segment_count} slide — bỏ qua gọi CIT Voice)!"
            ),
        );
    } else {
        logger.step(
            "Video/TTS",
            format!(
                "Đang tạo giọng đọc & phụ đề đo thực tế từng slide qua CIT Voice Studio ({base_url}, giọng: {}, tốc độ: {:.2}x, {} Hz, {segment_count} slide, {alignment_mode})...",
                voice_opt.as_deref().unwrap_or("mặc định model"),
                settings.tts_speed.clamp(0.5, 2.0),
                target_sample_rate.unwrap_or(DEFAULT_WAV_SAMPLE_RATE),
            ),
        );
    }

    let mut subtitles_endpoint_supported = true;
    let mut slide_wav_paths: Vec<PathBuf> = Vec::with_capacity(segment_count);
    let mut measured_durations: Vec<f64> = Vec::with_capacity(segment_count);
    let mut display_segments: Vec<String> = Vec::with_capacity(segment_count);
    let mut slide_raw_cues: Vec<Vec<CitRawCue>> = Vec::with_capacity(segment_count);
    let mut cache_hits: usize = 0;

    for (i, seg) in effective_narrations.iter().enumerate() {
        if let Some(flag) = cancel_flag {
            if flag.load(Ordering::SeqCst) {
                logger.warn(
                    "Video/TTS",
                    format!(
                        "Đã tạm dừng tạo giọng đọc tại slide {i}/{segment_count} (các slide đã tạo được giữ nguyên trong cache)."
                    ),
                );
                return Ok(TtsSynthesisOutcome::Paused {
                    completed_slides: i,
                    total_slides: segment_count,
                });
            }
        }

        let slide_wav = work_dir.join(format!("slide_{i:02}.wav"));
        let trimmed_tts = seg.tts_text.trim();
        let trimmed_display = seg.display_text.trim();

        let text_to_speak = if !trimmed_tts.is_empty() {
            trimmed_tts.to_string()
        } else if !trimmed_display.is_empty() {
            trimmed_display.to_string()
        } else {
            slides
                .get(i)
                .map(|s| s.heading.trim().to_string())
                .unwrap_or_default()
        };
        let text_to_display = if !trimmed_display.is_empty() {
            trimmed_display.to_string()
        } else {
            text_to_speak.clone()
        };

        let (slide_dur, raw_cues) = if text_to_speak.is_empty() {
            let sr = target_sample_rate.unwrap_or(DEFAULT_WAV_SAMPLE_RATE);
            write_silence_wav(&slide_wav, 1.0, sr, UNIFORM_WAV_CHANNELS)?;
            (1.0, Vec::new())
        } else {
            let cache_key =
                slide_tts_cache_key(&text_to_speak, voice_opt.as_deref(), settings.tts_speed);
            if let Some(cached) = cache_dir
                .and_then(|dir| try_load_cached_slide(dir, i, &cache_key, &slide_wav))
            {
                cache_hits += 1;
                if target_sample_rate.is_none() {
                    target_sample_rate = cached.sample_rate;
                }
                if !all_slides_cached {
                    logger.info(
                        "Video/TTS",
                        format!(
                            "CIT Voice cache HIT: slide {}/{segment_count} ({:.2}s — tái sử dụng không cần đọc lại)",
                            i + 1,
                            cached.duration_secs
                        ),
                    );
                }
                (cached.duration_secs, cached.cues)
            } else {
                logger.info(
                    "Video/TTS",
                    format!(
                        "CIT Voice Studio: slide {}/{segment_count} ({} ký tự)...",
                        i + 1,
                        text_to_speak.chars().count()
                    ),
                );
                let (_path, dur, cues) = synthesize_segment_with_subtitles(
                    &tts_client,
                    &subtitles_url,
                    &generate_url,
                    &mut subtitles_endpoint_supported,
                    &ffmpeg_bin,
                    work_dir,
                    &format!("slide_{i:02}"),
                    &text_to_speak,
                    &mut voice_opt,
                    settings.tts_speed,
                    &mut target_sample_rate,
                    &slide_wav,
                    logger,
                )
                .await?;
                if let Some(dir) = cache_dir {
                    save_cached_slide(
                        dir,
                        i,
                        &cache_key,
                        &slide_wav,
                        &CachedSlideAudioMeta {
                            duration_secs: dur,
                            sample_rate: target_sample_rate,
                            cues: cues.clone(),
                        },
                    );
                }
                (dur, cues)
            }
        };

        measured_durations.push(slide_dur);
        display_segments.push(text_to_display);
        slide_raw_cues.push(raw_cues);
        slide_wav_paths.push(slide_wav);
    }

    if cache_hits > 0 && !all_slides_cached {
        logger.info(
            "Video/TTS",
            format!("Đã tái sử dụng {cache_hits}/{segment_count} slide từ cache giọng đọc."),
        );
    }

    let final_sample_rate = target_sample_rate.unwrap_or(DEFAULT_WAV_SAMPLE_RATE);
    let gap_wav_path = work_dir.join("slide_gap.wav");
    let mut concat_inputs: Vec<PathBuf> = Vec::with_capacity(segment_count * 2);
    if segment_count > 1 {
        write_silence_wav(
            &gap_wav_path,
            SLIDE_GAP_SECS,
            final_sample_rate,
            UNIFORM_WAV_CHANNELS,
        )?;
    }
    for (i, slide_wav) in slide_wav_paths.iter().enumerate() {
        concat_inputs.push(slide_wav.clone());
        if i + 1 < segment_count {
            concat_inputs.push(gap_wav_path.clone());
        }
    }

    if concat_inputs.len() == 1 {
        fs::copy(&concat_inputs[0], wav_path).with_context(|| {
            format!(
                "Không thể sao chép file WAV slide sang '{}'",
                wav_path.display()
            )
        })?;
    } else {
        concat_wav_chunks_ffmpeg(
            &ffmpeg_bin,
            work_dir,
            "slides_concat.txt",
            &concat_inputs,
            wav_path,
            final_sample_rate,
        )
        .await?;
    }

    // Keep per-slide temp WAVs & gap WAV inside `work_dir` until the final MP4 is verified
    // and cleaned up at the end of the episode pipeline.

    let (slide_timings, subtitles, computed_total) = build_timed_cues_from_cit_cues(
        &display_segments,
        &measured_durations,
        &slide_raw_cues,
        SLIDE_GAP_SECS,
    );

    let total_duration_secs = read_wav_duration_secs(wav_path)
        .filter(|d| *d >= 0.5)
        .unwrap_or(computed_total);

    let size = fs::metadata(wav_path).map(|m| m.len()).unwrap_or(0);
    let mode_label = if subtitles_endpoint_supported {
        "cues đo thực tế từ CIT"
    } else {
        "ước lượng dự phòng"
    };
    logger.success(
        "Video/TTS",
        format!(
            "Tạo audio CIT Voice Studio thành công: {segment_count} slide, {} phụ đề ({mode_label}), {final_sample_rate} Hz, tổng {:.2}s ({:.1} KB).",
            subtitles.len(),
            total_duration_secs,
            size as f64 / 1024.0
        ),
    );

    Ok(TtsSynthesisOutcome::Completed(TtsSynthesisResult {
        wav_path: wav_path.to_path_buf(),
        total_duration_secs,
        slide_timings,
        subtitles,
    }))
}

/// Writes slide UTF-8 text files and builds an FFmpeg `-/filter:v` filtergraph
/// rendering clean 1280x720 slides synchronized over `total_duration_secs` (using exact
/// `slide_timings` when provided so even FFmpeg fallback stays frame-accurate).
pub fn build_slide_filter_script(
    work_dir: &Path,
    episode_index: usize,
    slides: &[SlideSpec],
    total_duration_secs: f64,
    slide_timings: Option<&[TimedSlideCue]>,
) -> Result<String> {
    let ui_font = find_ui_font_path();
    let mono_font = find_mono_font_path();

    let ui_font_opt = ui_font
        .as_deref()
        .map(|p| format!("fontfile='{}':", escape_ffmpeg_filter_path(p)))
        .unwrap_or_default();
    let mono_font_opt = mono_font
        .as_deref()
        .map(|p| format!("fontfile='{}':", escape_ffmpeg_filter_path(p)))
        .unwrap_or_default();

    let effective_slides: Vec<SlideSpec> = if slides.is_empty() {
        vec![SlideSpec {
            heading: format!("Episode #{episode_index}"),
            bullets: vec!["Auto YouTube Studio".to_string()],
            code_snippet: None,
            narration: String::new(),
            tts_narration: String::new(),
        }]
    } else {
        slides.to_vec()
    };

    let slide_count = effective_slides.len();
    let total_dur = total_duration_secs.max(3.0);
    let per_slide = total_dur / (slide_count as f64);

    let mut filters: Vec<String> = vec![
        // Top blue accent bar
        "drawbox=x=0:y=0:w=1280:h=8:color=0x3B82F6:t=fill".to_string(),
        // Main card container
        "drawbox=x=56:y=156:w=1168:h=504:color=0x1E293B@0.95:t=fill".to_string(),
        // Subtle card border
        "drawbox=x=56:y=156:w=1168:h=504:color=0x334155:t=2".to_string(),
    ];

    for (i, slide) in effective_slides.iter().enumerate() {
        let (start, end) = if let Some(cue) = slide_timings.and_then(|list| {
            list.iter()
                .find(|c| c.slide_index == i)
                .or_else(|| list.get(i))
        }) {
            let s = cue.start_secs.max(0.0);
            let e = if i + 1 == slide_count {
                cue.end_secs.max(total_dur) + 0.5
            } else {
                cue.end_secs
            };
            (s, e)
        } else {
            let s = (i as f64) * per_slide;
            let e = if i + 1 == slide_count {
                total_dur + 0.5
            } else {
                ((i + 1) as f64) * per_slide
            };
            (s, e)
        };
        let enable = format!("between(t\\,{start:.2}\\,{end:.2})");

        // Badge file: "EPISODE 01  |  SLIDE 1 / 4"
        let badge_path = work_dir.join(format!("slide_{i:02}_badge.txt"));
        fs::write(
            &badge_path,
            format!(
                "EPISODE {:02}  |  SLIDE {} / {}",
                episode_index,
                i + 1,
                slide_count
            ),
        )?;

        filters.push(format!(
            "drawtext={font}textfile='{file}':fontcolor=0x60A5FA:fontsize=20:x=64:y=34:enable='{enable}'",
            font = ui_font_opt,
            file = escape_ffmpeg_filter_path(&badge_path),
            enable = enable
        ));

        // Heading file
        let heading_path = work_dir.join(format!("slide_{i:02}_heading.txt"));
        let wrapped_heading = wrap_text(&slide.heading, 48);
        fs::write(&heading_path, wrapped_heading)?;

        filters.push(format!(
            "drawtext={font}textfile='{file}':fontcolor=0xF8FAFC:fontsize=38:line_spacing=8:x=64:y=72:enable='{enable}'",
            font = ui_font_opt,
            file = escape_ffmpeg_filter_path(&heading_path),
            enable = enable
        ));

        // Bullets file
        let has_code = slide
            .code_snippet
            .as_deref()
            .map(|c| !c.trim().is_empty())
            .unwrap_or(false);

        let bullets_text = slide
            .bullets
            .iter()
            .take(if has_code { 4 } else { 6 })
            .map(|b| format!("• {}", wrap_text(b, 64).replace('\n', "\n  ")))
            .collect::<Vec<_>>()
            .join("\n\n");

        if !bullets_text.trim().is_empty() {
            let bullets_path = work_dir.join(format!("slide_{i:02}_bullets.txt"));
            fs::write(&bullets_path, bullets_text)?;

            filters.push(format!(
                "drawtext={font}textfile='{file}':fontcolor=0xE2E8F0:fontsize=28:line_spacing=10:x=92:y=196:enable='{enable}'",
                font = ui_font_opt,
                file = escape_ffmpeg_filter_path(&bullets_path),
                enable = enable
            ));
        }

        // Optional code block
        if let Some(code) = slide
            .code_snippet
            .as_deref()
            .filter(|c| !c.trim().is_empty())
        {
            let code_lines: String = code
                .lines()
                .take(6)
                .map(|line| line.chars().take(68).collect::<String>())
                .collect::<Vec<_>>()
                .join("\n");
            let code_path = work_dir.join(format!("slide_{i:02}_code.txt"));
            fs::write(&code_path, code_lines)?;

            filters.push(format!(
                "drawbox=x=92:y=456:w=1096:h=176:color=0x0B1120@0.95:t=fill:enable='{enable}'",
                enable = enable
            ));
            filters.push(format!(
                "drawtext={font}textfile='{file}':fontcolor=0x38BDF8:fontsize=22:line_spacing=6:x=116:y=476:enable='{enable}'",
                font = mono_font_opt,
                file = escape_ffmpeg_filter_path(&code_path),
                enable = enable
            ));
        }
    }

    // Footer watermark
    let footer_path = work_dir.join("footer.txt");
    fs::write(&footer_path, "Auto YouTube Studio")?;
    filters.push(format!(
        "drawtext={font}textfile='{file}':fontcolor=0x64748B:fontsize=18:x=64:y=676",
        font = ui_font_opt,
        file = escape_ffmpeg_filter_path(&footer_path),
    ));

    Ok(filters.join(",\n"))
}

/// Builds the exact argument list for FFmpeg to render a YouTube-compatible 720p H.264/AAC MP4.
pub fn build_ffmpeg_render_args(
    filter_script_path: &Path,
    wav_path: &Path,
    total_duration_secs: f64,
    output_path: &Path,
) -> Vec<String> {
    let dur_str = format!("{:.2}", total_duration_secs.max(1.0));
    vec![
        "-y".to_string(),
        "-f".to_string(),
        "lavfi".to_string(),
        "-i".to_string(),
        format!("color=c=0x0F172A:s=1280x720:r=24:d={dur_str}"),
        "-i".to_string(),
        wav_path.to_string_lossy().to_string(),
        "-/filter:v".to_string(),
        filter_script_path.to_string_lossy().to_string(),
        "-map".to_string(),
        "0:v:0".to_string(),
        "-map".to_string(),
        "1:a:0".to_string(),
        "-c:v".to_string(),
        "libx264".to_string(),
        "-preset".to_string(),
        "fast".to_string(),
        "-pix_fmt".to_string(),
        "yuv420p".to_string(),
        "-c:a".to_string(),
        "aac".to_string(),
        "-b:a".to_string(),
        "192k".to_string(),
        "-movflags".to_string(),
        "+faststart".to_string(),
        "-shortest".to_string(),
        output_path.to_string_lossy().to_string(),
    ]
}

/// Renders a 16:9 H.264/AAC MP4 video from an already-generated WAV audio file and `EpisodeScript`.
pub async fn render_video_from_audio(
    settings: &AppSettings,
    plan_id: &str,
    episode: &Episode,
    script: &EpisodeScript,
    work_dir: &Path,
    wav_path: &Path,
    audio_duration_secs: f64,
    slide_timings: Option<&[TimedSlideCue]>,
    subtitles: Option<&[TimedSubtitleCue]>,
    metadata_json_path: Option<&Path>,
    logger: &AppLogger,
) -> Result<PathBuf> {
    let out_base = if settings.output_dir.trim().is_empty() {
        PathBuf::from("output")
    } else {
        PathBuf::from(settings.output_dir.trim())
    };
    let plan_dir = out_base.join(plan_id);
    fs::create_dir_all(&plan_dir)
        .with_context(|| format!("Failed to create output dir '{}'", plan_dir.display()))?;

    let output_path = plan_dir.join(format!("ep_{:02}.mp4", episode.index));

    // Prefer Remotion 16:9 (1920x1080 @ 30fps) when remotion-template/node_modules is installed.
    // Falls back cleanly to the built-in FFmpeg 16:9 renderer if Node/Remotion is unavailable or fails.
    if !cfg!(test) {
        if let Some(remotion_dir) = find_remotion_template_dir() {
            match try_render_with_remotion(
                &remotion_dir,
                settings,
                episode,
                script,
                work_dir,
                wav_path,
                audio_duration_secs,
                slide_timings,
                subtitles,
                metadata_json_path,
                &output_path,
                logger,
            )
            .await
            {
                Ok(()) => return Ok(output_path),
                Err(err) => {
                    if is_strict_agy_pass2_mode(settings) {
                        return Err(err);
                    }
                    logger.warn(
                        "Video/Remotion",
                        format!(
                            "Remotion render không thành công ({err}). Tự động chuyển sang FFmpeg 16:9 dự phòng..."
                        ),
                    );
                }
            }
        } else if is_strict_agy_pass2_mode(settings) {
            let msg = "Bước 2 agy CLI Remotion đang bật nhưng chưa tìm thấy remotion-template/node_modules (chạy `cd remotion-template && npm install`). Dừng render tập này (không fallback sang FFmpeg).";
            logger.error("Video/AgyPass2", msg);
            return Err(anyhow!("{msg}"));
        } else {
            logger.warn(
                "Video/Remotion",
                "Chưa tìm thấy remotion-template/node_modules (chạy `cd remotion-template && npm install` để bật render Remotion 1920x1080). Đang dùng FFmpeg dự phòng.",
            );
        }
    }

    logger.step(
        "Video/Render",
        format!(
            "Đang chuẩn bị {} slides 1280x720 cho Tập #{}...",
            script.slides.len().max(1),
            episode.index
        ),
    );

    let filter_script = build_slide_filter_script(
        work_dir,
        episode.index,
        &script.slides,
        audio_duration_secs,
        slide_timings,
    )?;
    let filter_script_path = work_dir.join("slides_filter.txt");
    fs::write(&filter_script_path, &filter_script).with_context(|| {
        format!(
            "Failed to write FFmpeg filter script '{}'",
            filter_script_path.display()
        )
    })?;

    let ffmpeg_bin = resolve_ffmpeg_bin(settings);
    let args = build_ffmpeg_render_args(
        &filter_script_path,
        wav_path,
        audio_duration_secs,
        &output_path,
    );

    logger.step(
        "Video/Render",
        format!(
            "Đang encode H.264 + AAC bằng FFmpeg -> '{}'...",
            output_path.display()
        ),
    );

    let output = Command::new(&ffmpeg_bin)
        .args(&args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .await
        .with_context(|| {
            format!(
                "Không thể thực thi FFmpeg tại '{}'. Hãy kiểm tra cài đặt FFmpeg trong Settings.",
                ffmpeg_bin
            )
        })?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let tail: String = stderr
            .lines()
            .rev()
            .take(8)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect::<Vec<_>>()
            .join(" | ");
        return Err(anyhow!("FFmpeg render thất bại: {tail}"));
    }

    let file_size = fs::metadata(&output_path).map(|m| m.len()).unwrap_or(0);
    if file_size == 0 {
        return Err(anyhow!(
            "FFmpeg hoàn tất nhưng file đầu ra '{}' bị rỗng.",
            output_path.display()
        ));
    }

    let size_label = if file_size >= 1024 * 1024 {
        format!("{:.2} MB", file_size as f64 / (1024.0 * 1024.0))
    } else {
        format!("{:.1} KB", file_size as f64 / 1024.0)
    };

    logger.success(
        "Video/Render",
        format!(
            "Render hoàn tất Tập #{}: '{}' ({size_label}).",
            episode.index,
            output_path.display()
        ),
    );

    Ok(output_path)
}

/// Convenience helper that prepares the temporary working directory for an episode.
pub fn episode_work_dir(settings: &AppSettings, plan_id: &str, episode_index: usize) -> PathBuf {
    let out_base = if settings.output_dir.trim().is_empty() {
        PathBuf::from("output")
    } else {
        PathBuf::from(settings.output_dir.trim())
    };
    out_base
        .join(plan_id)
        .join(format!(".tmp_ep_{:02}", episode_index))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escape_ffmpeg_filter_path_escapes_windows_drive_and_slashes() {
        let p = Path::new(r"C:\Users\DevT\output\ep_01\slide_00.txt");
        let escaped = escape_ffmpeg_filter_path(p);
        assert_eq!(escaped, r"C\:/Users/DevT/output/ep_01/slide_00.txt");
    }

    #[test]
    fn wrap_text_wraps_long_lines_preserving_words() {
        let input = "Học lập trình Rust cơ bản và nâng cao cho người mới bắt đầu";
        let wrapped = wrap_text(input, 20);
        for line in wrapped.lines() {
            assert!(line.chars().count() <= 20, "line too long: {line}");
        }
        assert!(wrapped.contains("Rust"));
    }

    #[test]
    fn build_ffmpeg_render_args_has_youtube_compatible_codecs() {
        let args = build_ffmpeg_render_args(
            Path::new("tmp/filter.txt"),
            Path::new("tmp/narration.wav"),
            15.5,
            Path::new("output/plan1/ep_01.mp4"),
        );
        assert!(args.contains(&"-/filter:v".to_string()));
        assert!(!args.contains(&"-filter_script:v".to_string()));
        assert!(args.contains(&"libx264".to_string()));
        assert!(args.contains(&"yuv420p".to_string()));
        assert!(args.contains(&"aac".to_string()));
        assert!(args.contains(&"-shortest".to_string()));
        assert!(args.contains(&"+faststart".to_string()));
        assert_eq!(args.last().unwrap(), "output/plan1/ep_01.mp4");
    }

    #[tokio::test]
    async fn render_video_from_audio_e2e_vietnamese_slides() {
        // Skip gracefully only if ffmpeg is not installed in the test environment.
        let ffmpeg_available = std::process::Command::new("ffmpeg")
            .arg("-version")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if !ffmpeg_available {
            return;
        }

        let unique_dir =
            std::env::temp_dir().join(format!("auto_yt_e2e_ffmpeg_{}", uuid::Uuid::new_v4()));
        let work_dir = unique_dir.join("work");
        let out_root = unique_dir.join("out");
        fs::create_dir_all(&work_dir).unwrap();
        fs::create_dir_all(&out_root).unwrap();

        let wav_path = work_dir.join("test_narration.wav");
        let wav_status = std::process::Command::new("ffmpeg")
            .args([
                "-y",
                "-f",
                "lavfi",
                "-i",
                "anullsrc=r=44100:cl=stereo",
                "-t",
                "2.0",
                "-c:a",
                "pcm_s16le",
            ])
            .arg(&wav_path)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .expect("ffmpeg should generate silent wav");
        assert!(wav_status.success(), "failed to generate test WAV");

        let mut settings = AppSettings::default();
        settings.output_dir = out_root.to_string_lossy().to_string();

        let episode = Episode {
            index: 1,
            title: "Tập 1: Khởi đầu với Rust".to_string(),
            description: "Giới thiệu Ownership và Borrowing".to_string(),
            scheduled_date: "2026-12-06".to_string(),
            ..Episode::default()
        };

        let script = EpisodeScript {
            title: "Tập 1: Khởi đầu với Rust".to_string(),
            description: "Mô tả tiếng Việt có dấu".to_string(),
            tags: vec!["rust".to_string(), "lập trình".to_string()],
            narration_script: "Xin chào các bạn đến với khóa học lập trình Rust.".to_string(),
            slides: vec![
                SlideSpec {
                    heading: "Giới thiệu lập trình Rust cơ bản".to_string(),
                    bullets: vec![
                        "An toàn bộ nhớ không cần Garbage Collector".to_string(),
                        "Hiệu năng tương đương C/C++ trong thực tế".to_string(),
                    ],
                    code_snippet: Some(
                        "fn main() {\n    println!(\"Xin chào Rust!\");\n}".to_string(),
                    ),
                    narration: String::new(),
                    tts_narration: String::new(),
                },
                SlideSpec {
                    heading: "Tổng kết & Bài học tiếp theo".to_string(),
                    bullets: vec!["Thực hành Ownership & Borrowing".to_string()],
                    code_snippet: None,
                    narration: String::new(),
                    tts_narration: String::new(),
                },
            ],
        };

        let logger = AppLogger::new(crate::logger::LogBuffer::with_capacity(64), None);

        let mp4_path = render_video_from_audio(
            &settings, "plan_e2e", &episode, &script, &work_dir, &wav_path, 2.0, None, None, None,
            &logger,
        )
        .await
        .expect("render_video_from_audio should succeed with installed FFmpeg");

        assert!(mp4_path.exists(), "rendered MP4 should exist");
        let bytes = fs::read(&mp4_path).expect("should read rendered MP4");
        assert!(bytes.len() > 1024, "rendered MP4 should be non-empty");
        assert_eq!(
            &bytes[4..8],
            b"ftyp",
            "output should be a valid MP4 container"
        );

        let _ = fs::remove_dir_all(&unique_dir);
    }

    #[test]
    fn write_episode_metadata_json_and_pass2_prompt_work_end_to_end() {
        let unique_dir = std::env::temp_dir().join(format!("ays_meta_test_{}", Uuid::new_v4()));
        let mut settings = AppSettings::default();
        settings.output_dir = unique_dir.to_string_lossy().to_string();
        settings.gemini_backend = GeminiBackend::Cli;

        let episode = Episode {
            id: "ep-42".to_string(),
            index: 7,
            title: "Tại sao Rust nhanh như C++?".to_string(),
            description: "Phân tích kỹ thuật về zero-cost abstractions.".to_string(),
            tags: vec!["rust".to_string(), "systems".to_string()],
            content_outline: "Hook -> Tradeoff -> Borrow Checker -> Benchmark".to_string(),
            narration_script: "Xin chào các bạn.".to_string(),
            slides: Vec::new(),
            target_duration_mins: 5.0,
            scheduled_date: "2026-12-08".to_string(),
            scheduled_time: "19:00".to_string(),
            status: crate::models::EpisodeStatus::GeneratingScript,
            video_path: None,
            thumbnail_path: None,
            youtube_video_id: None,
            youtube_url: None,
            published_at: None,
            error_message: None,
            ..Episode::default()
        };
        let script = EpisodeScript {
            title: episode.title.clone(),
            description: episode.description.clone(),
            tags: episode.tags.clone(),
            narration_script: "Rust biên dịch trực tiếp ra mã máy tối ưu.".to_string(),
            slides: vec![SlideSpec {
                heading: "Zero-Cost Abstractions".to_string(),
                bullets: vec!["Không có Garbage Collector".to_string()],
                code_snippet: Some("fn main() {}".to_string()),
                narration: "Rust biên dịch trực tiếp ra mã máy tối ưu.".to_string(),
                tts_narration: String::new(),
            }],
        };

        let wav = unique_dir.join("narration.wav");
        let timings = vec![TimedSlideCue {
            slide_index: 0,
            start_secs: 0.0,
            end_secs: 123.45,
            duration_secs: 123.45,
        }];
        let subs = vec![TimedSubtitleCue {
            start_secs: 0.0,
            end_secs: 5.0,
            text: "Rust biên dịch trực tiếp ra mã máy tối ưu.".to_string(),
        }];
        let meta_path = write_episode_metadata_json(
            &settings,
            "plan_abc",
            &episode,
            &script,
            Some(&wav),
            Some(123.45),
            Some(&timings),
            Some(&subs),
        )
        .expect("write_episode_metadata_json should succeed");

        assert!(meta_path.ends_with(Path::new("plan_abc").join("ep_07_metadata.json")));
        let raw = fs::read_to_string(&meta_path).expect("metadata JSON should be readable");
        let parsed: EpisodeMetadata =
            serde_json::from_str(&raw).expect("metadata JSON should deserialize cleanly");
        assert_eq!(parsed.plan_id, "plan_abc");
        assert_eq!(parsed.episode_id, "ep-42");
        assert_eq!(parsed.index, 7);
        assert_eq!(parsed.slides.len(), 1);
        assert_eq!(
            parsed.slides[0].narration,
            "Rust biên dịch trực tiếp ra mã máy tối ưu."
        );
        assert_eq!(parsed.duration_secs, Some(123.45));
        assert_eq!(parsed.slide_timings.len(), 1);
        assert_eq!(parsed.subtitles.len(), 1);
        assert!(parsed
            .audio_path
            .as_deref()
            .unwrap_or("")
            .contains("narration.wav"));

        let pass2_prompt = build_agy_video_pass2_prompt(
            &settings,
            &meta_path,
            "audio/AutoEpisode/ep_07_test.wav",
            123.45,
        );
        assert!(pass2_prompt.contains("GeneratedEpisode.tsx"));
        assert!(pass2_prompt.contains("AutoEpisodeProps"));
        assert!(pass2_prompt.contains("audio/AutoEpisode/ep_07_test.wav"));
        assert!(pass2_prompt.contains("123.45"));

        let gen_args = build_remotion_render_args_for(
            REMOTION_GENERATED_COMPOSITION_ID,
            Path::new("out/ep_07.mp4"),
            Path::new("tmp/props.json"),
        );
        assert_eq!(gen_args[2], "GeneratedEpisodeVideo");

        let _ = fs::remove_dir_all(&unique_dir);
    }

    #[test]
    fn read_wav_duration_parses_valid_pcm_header() {
        let temp_dir = std::env::temp_dir().join(format!("auto_yt_test_wav_{}", Uuid::new_v4()));
        let _ = fs::create_dir_all(&temp_dir);
        let wav_path = temp_dir.join("test_2s.wav");

        // Build minimal 44-byte PCM WAV header: 44100 Hz, 16-bit mono => byte_rate = 88200, data = 176400 (2.0s)
        let mut header = Vec::new();
        header.extend_from_slice(b"RIFF");
        header.extend_from_slice(&(36u32 + 176_400).to_le_bytes());
        header.extend_from_slice(b"WAVE");
        header.extend_from_slice(b"fmt ");
        header.extend_from_slice(&16u32.to_le_bytes()); // PCM fmt chunk size
        header.extend_from_slice(&1u16.to_le_bytes()); // PCM format
        header.extend_from_slice(&1u16.to_le_bytes()); // channels
        header.extend_from_slice(&44100u32.to_le_bytes()); // sample rate
        header.extend_from_slice(&88200u32.to_le_bytes()); // byte rate
        header.extend_from_slice(&2u16.to_le_bytes()); // block align
        header.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
        header.extend_from_slice(b"data");
        header.extend_from_slice(&176_400u32.to_le_bytes());

        fs::write(&wav_path, &header).unwrap();
        let dur = read_wav_duration_secs(&wav_path).expect("should parse wav duration");
        assert!((dur - 2.0).abs() < 0.001);
        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn build_remotion_episode_props_populates_channel_slides_and_audio() {
        let mut settings = AppSettings::default();
        settings.youtube_channel_name = "CƯỜNG IT STUDIO".to_string();

        let episode = Episode {
            index: 3,
            title: "Tập 3: Async Rust".to_string(),
            description: "Giới thiệu Tokio".to_string(),
            ..Episode::default()
        };
        let script = EpisodeScript {
            title: "Tập 3: Async Rust".to_string(),
            description: "Chi tiết Tokio".to_string(),
            tags: vec!["rust".to_string()],
            narration_script: "Xin chào các bạn đến với Async Rust.".to_string(),
            slides: vec![SlideSpec {
                heading: "Tokio Runtime".to_string(),
                bullets: vec!["Non-blocking I/O".to_string()],
                code_snippet: Some("  tokio::spawn(async {});  ".to_string()),
                narration: "  Xin chào các bạn đến với Async Rust.  ".to_string(),
                tts_narration: String::new(),
            }],
        };

        let timings = vec![TimedSlideCue {
            slide_index: 0,
            start_secs: 0.0,
            end_secs: 42.5,
            duration_secs: 42.5,
        }];
        let subs = vec![TimedSubtitleCue {
            start_secs: 0.0,
            end_secs: 4.2,
            text: "Xin chào các bạn đến với Async Rust.".to_string(),
        }];
        let props = build_remotion_episode_props(
            &settings,
            &episode,
            &script,
            r"audio\AutoEpisode\ep_03.wav",
            42.5,
            Some(&timings),
            Some(&subs),
        );

        assert_eq!(props.channel_name, "CƯỜNG IT STUDIO");
        assert_eq!(props.episode_index, 3);
        assert_eq!(props.audio_path, "audio/AutoEpisode/ep_03.wav");
        assert!((props.duration_in_secs - 42.5).abs() < 0.001);
        assert_eq!(props.slides.len(), 1);
        assert_eq!(props.slides[0].start_secs, Some(0.0));
        assert_eq!(props.slides[0].end_secs, Some(42.5));
        assert_eq!(
            props.slides[0].narration.as_deref(),
            Some("Xin chào các bạn đến với Async Rust.")
        );
        assert_eq!(props.subtitles.as_ref().map(|s| s.len()), Some(1));
        assert_eq!(
            props.slides[0].code_snippet.as_deref(),
            Some("tokio::spawn(async {});")
        );
    }

    #[test]
    fn build_remotion_render_args_targets_16x9_composition_with_h264_aac() {
        let args = build_remotion_render_args(
            Path::new("C:/out/ep_01.mp4"),
            Path::new("C:/tmp/remotion_props.json"),
        );
        assert_eq!(args[0], "remotion");
        assert_eq!(args[1], "render");
        assert_eq!(args[2], REMOTION_COMPOSITION_ID);
        assert_eq!(args[3], "C:/out/ep_01.mp4");
        assert!(args
            .iter()
            .any(|a| a == "--props=C:/tmp/remotion_props.json"));
        assert!(args.iter().any(|a| a == "--codec=h264"));
        assert!(args.iter().any(|a| a == "--pixel-format=yuv420p"));
        assert!(args.iter().any(|a| a == "--audio-codec=aac"));
        assert!(args.iter().any(|a| a == "--overwrite"));
    }

    #[test]
    fn find_remotion_template_dir_requires_package_root_and_node_modules() {
        let temp_dir = std::env::temp_dir().join(format!("ays-remotion-dir-{}", Uuid::new_v4()));
        let tpl = temp_dir.join(REMOTION_TEMPLATE_DIR);
        fs::create_dir_all(tpl.join("src")).unwrap();
        fs::write(tpl.join("package.json"), "{}").unwrap();
        fs::write(tpl.join("src").join("Root.tsx"), "").unwrap();

        // Missing node_modules -> None
        assert!(find_remotion_template_dir_in(&temp_dir).is_none());

        // With node_modules -> Some(tpl)
        fs::create_dir_all(tpl.join("node_modules")).unwrap();
        assert_eq!(find_remotion_template_dir_in(&temp_dir), Some(tpl));

        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn cit_voice_url_and_endpoint_builders_normalize_slashes_and_defaults() {
        assert_eq!(normalize_cit_voice_base_url(""), "http://127.0.0.1:8001");
        assert_eq!(
            normalize_cit_voice_base_url("  http://127.0.0.1:8001///  "),
            "http://127.0.0.1:8001"
        );
        assert_eq!(
            build_cit_voice_endpoint("http://localhost:8001/", "/api/tts/generate"),
            "http://localhost:8001/api/tts/generate"
        );
        assert_eq!(
            build_cit_voice_endpoint("", "health"),
            "http://127.0.0.1:8001/health"
        );
    }

    #[test]
    fn cit_voice_payload_builder_formats_fields_and_sanitizes_legacy_voice() {
        assert_eq!(sanitize_cit_voice_id(""), None);
        assert_eq!(sanitize_cit_voice_id("vi-VN-HoaiMyNeural"), None);
        assert_eq!(
            sanitize_cit_voice_id("  Hải Đăng  ").as_deref(),
            Some("Hải Đăng")
        );

        let payload = build_cit_voice_generate_payload("Xin chào các bạn!", Some("Hải Đăng"), 1.15);
        assert_eq!(payload["text"], "Xin chào các bạn!");
        assert_eq!(payload["voice_id"], "Hải Đăng");
        assert_eq!(payload["format"], "wav");
        assert_eq!(payload["use_pronunciation_dict"], true);
        assert!((payload["speed"].as_f64().unwrap() - 1.15).abs() < 0.01);

        // Omitting voice_id lets CIT Voice Studio use the active model's default voice,
        // and out-of-range speed is clamped cleanly to 0.5..=2.0.
        let payload_default = build_cit_voice_generate_payload("Test", None, 4.0);
        assert!(payload_default.get("voice_id").is_none());
        assert!((payload_default["speed"].as_f64().unwrap() - 2.0).abs() < 0.01);
    }

    #[test]
    fn parse_cit_voices_json_extracts_vietnamese_voice_metadata() {
        let raw = r#"[
            {"id": "Hải Đăng", "name": "Hải Đăng", "description": "Nam · Bắc · Tự nhiên · 48 kHz"},
            {"id": "Mai Anh", "name": "Mai Anh", "description": "Nữ · Bắc · Tin tức · 48 kHz"}
        ]"#;
        let voices = parse_cit_voices_json(raw);
        assert_eq!(voices.len(), 2);
        assert_eq!(voices[0].id, "Hải Đăng");
        assert_eq!(voices[1].name, "Mai Anh");
        assert!(voices[1].description.contains("Tin tức"));
    }

    #[test]
    fn split_narration_for_tts_splits_long_vietnamese_text_on_sentence_boundaries() {
        let long_text = "Xin chào các bạn đến với kênh công nghệ. Hôm nay chúng ta sẽ tìm hiểu về Rust và lập trình bất đồng bộ! Bạn có biết Tokio giúp xử lý hàng nghìn kết nối đồng thời không? Hãy cùng bắt đầu ngay sau đây.";
        let chunks = split_narration_for_tts(long_text, 90);
        assert!(
            chunks.len() >= 2,
            "expected multiple chunks, got {:?}",
            chunks
        );
        for chunk in &chunks {
            assert!(
                chunk.chars().count() <= 90,
                "chunk exceeded limit: '{}' ({})",
                chunk,
                chunk.chars().count()
            );
        }
        let rejoined = chunks.join(" ");
        assert!(rejoined.contains("Tokio"));
        assert!(rejoined.contains("bắt đầu ngay sau đây."));
    }

    #[test]
    fn allocate_narration_to_slides_distributes_sentences_without_dropping() {
        let slides = vec![
            SlideSpec {
                heading: "Mở đầu".to_string(),
                bullets: vec!["Tổng quan".to_string()],
                code_snippet: None,
                narration: String::new(),
                tts_narration: String::new(),
            },
            SlideSpec {
                heading: "Kiến trúc Borrow Checker & Ownership chi tiết".to_string(),
                bullets: vec![
                    "Quản lý bộ nhớ ngay tại compile time không cần Garbage Collector".to_string(),
                    "Mỗi giá trị chỉ có một chủ sở hữu duy nhất tại một thời điểm".to_string(),
                    "Ngăn chặn data race khi lập trình đa luồng hiệu năng cao".to_string(),
                ],
                code_snippet: None,
                narration: String::new(),
                tts_narration: String::new(),
            },
            SlideSpec {
                heading: "Tổng kết".to_string(),
                bullets: vec!["Bài học rút ra".to_string()],
                code_snippet: None,
                narration: String::new(),
                tts_narration: String::new(),
            },
        ];
        let narration = "Câu một mở đầu tập phim. Câu hai giới thiệu bối cảnh thực tế. Câu ba giải thích cơ chế sở hữu trong Rust. Câu bốn phân tích về tốc độ 3.5 lần so với runtime cũ! Câu năm chứng minh tính an toàn bộ nhớ? Câu sáu đúc kết bài học quan trọng.";
        let allocated = allocate_narration_to_slides(narration, &slides);

        assert_eq!(allocated.len(), 3);
        // Every slide must receive at least 1 sentence when sentences.len() >= slides.len().
        for (i, seg) in allocated.iter().enumerate() {
            assert!(!seg.trim().is_empty(), "slide {i} should have narration");
        }
        // Slide 2 has much heavier content weight, so it should receive more sentences than slide 0/2.
        assert!(allocated[1].chars().count() > allocated[0].chars().count());
        // Zero sentences dropped, order preserved, decimal 3.5 intact.
        let combined = allocated.join(" ");
        assert!(combined.contains("Câu một mở đầu tập phim."));
        assert!(combined.contains("3.5 lần"));
        assert!(combined.contains("Câu sáu đúc kết bài học quan trọng."));
    }

    #[test]
    fn resolve_narration_segments_for_slides_maps_per_slide_narration_1_to_1_without_shifting() {
        let short_intro = "Chào mừng bạn đến với tập hôm nay.";
        let very_long_body = "Rust loại bỏ hoàn toàn Garbage Collector bằng hệ thống Ownership kiểm tra ngay lúc biên dịch. \
            Mỗi vùng nhớ trên heap chỉ có đúng một chủ sở hữu duy nhất tại bất kỳ thời điểm nào. \
            Khi biến đi ra khỏi phạm vi, trình biên dịch tự động chèn lệnh giải phóng bộ nhớ với chi phí bằng 0. \
            Nhờ vậy độ trễ đuôi P99 giữ ổn định tuyệt đối mà không bao giờ bị dừng đột ngột bởi GC pause.";
        let short_outro = "Hẹn gặp lại bạn ở tập sau!";

        let slides = vec![
            SlideSpec {
                heading: "Mở đầu cực dài về kiến trúc tổng thể hệ thống phân tán hiện đại"
                    .to_string(),
                bullets: vec![
                    "Bullet 1 rất dài nhằm cố tình đánh lừa bộ tách theo trọng số nội dung"
                        .to_string(),
                    "Bullet 2 cũng rất dài để kiểm chứng tuyệt đối không bị dịch câu".to_string(),
                ],
                code_snippet: None,
                narration: format!("  {short_intro}  "),
                tts_narration: String::new(),
            },
            SlideSpec {
                heading: "Ownership".to_string(),
                bullets: vec!["Zero-cost".to_string()],
                code_snippet: None,
                narration: very_long_body.to_string(),
                tts_narration: String::new(),
            },
            SlideSpec {
                heading: "Kết".to_string(),
                bullets: vec![],
                code_snippet: None,
                narration: short_outro.to_string(),
                tts_narration: String::new(),
            },
        ];

        // Even if top-level narration_script has different text, per-slide narration wins 1:1.
        let segments = resolve_narration_segments_for_slides("Văn bản tổng không liên quan.", &slides);
        assert_eq!(segments.len(), 3);
        assert_eq!(segments[0], short_intro);
        assert_eq!(segments[1], very_long_body);
        assert_eq!(segments[2], short_outro);
    }

    #[test]
    fn resolve_narration_segments_for_slides_falls_back_to_heading_only_for_empty_sibling() {
        let slides = vec![
            SlideSpec {
                heading: "Mở đầu".to_string(),
                bullets: vec![],
                code_snippet: None,
                narration: "Lời thoại riêng của slide đầu tiên.".to_string(),
                tts_narration: String::new(),
            },
            SlideSpec {
                heading: "  Sơ đồ bộ nhớ Stack và Heap  ".to_string(),
                bullets: vec![],
                code_snippet: None,
                narration: "   ".to_string(),
                tts_narration: String::new(),
            },
            SlideSpec {
                heading: "Tổng kết".to_string(),
                bullets: vec![],
                code_snippet: None,
                narration: "Lời thoại riêng của slide cuối cùng.".to_string(),
                tts_narration: String::new(),
            },
        ];

        let segments = resolve_narration_segments_for_slides("ignored", &slides);
        assert_eq!(segments.len(), 3);
        assert_eq!(segments[0], "Lời thoại riêng của slide đầu tiên.");
        assert_eq!(segments[1], "Sơ đồ bộ nhớ Stack và Heap");
        assert_eq!(segments[2], "Lời thoại riêng của slide cuối cùng.");
    }

    #[test]
    fn resolve_narration_segments_for_slides_legacy_empty_narration_falls_back_to_splitter() {
        let slides = vec![
            SlideSpec {
                heading: "Mở đầu".to_string(),
                bullets: vec!["Giới thiệu".to_string()],
                code_snippet: None,
                narration: String::new(),
                tts_narration: String::new(),
            },
            SlideSpec {
                heading: "Phân tích chuyên sâu về Borrow Checker và Lifetime".to_string(),
                bullets: vec![
                    "Kiểm tra tham chiếu tại compile time".to_string(),
                    "Tránh lỗi use-after-free và dangling pointer".to_string(),
                ],
                code_snippet: None,
                narration: "   ".to_string(),
                tts_narration: String::new(),
            },
            SlideSpec {
                heading: "Tổng kết".to_string(),
                bullets: vec!["Kết luận".to_string()],
                code_snippet: None,
                narration: String::new(),
                tts_narration: String::new(),
            },
        ];
        let legacy_script =
            "Câu một mở đầu. Câu hai giới thiệu vấn đề. Câu ba phân tích Borrow Checker. Câu bốn kết luận bài học.";
        let segments = resolve_narration_segments_for_slides(legacy_script, &slides);
        let expected = allocate_narration_to_slides(legacy_script, &slides);
        assert_eq!(segments, expected);
        assert_eq!(segments.len(), 3);
        assert!(segments.iter().all(|s| !s.trim().is_empty()));
    }

    #[test]
    fn build_timed_cues_from_durations_computes_exact_cumulative_timings_and_bounded_subtitles() {
        let segments = vec![
            "Xin chào các bạn đến với chuyên đề Rust hiệu năng cao. Hôm nay chúng ta sẽ đi sâu vào bộ nhớ.".to_string(),
            "Borrow Checker kiểm tra toàn bộ quyền sở hữu ngay lúc biên dịch.".to_string(),
            "Cảm ơn các bạn đã theo dõi video này.".to_string(),
        ];
        let durations = vec![4.0, 3.0, 2.5];
        let (slide_timings, subtitles, total) =
            build_timed_cues_from_durations(&segments, &durations, SLIDE_GAP_SECS);

        assert_eq!(slide_timings.len(), 3);
        // Slide 0: [0.0, 4.35] (4.0s speech + 0.35s gap)
        assert!((slide_timings[0].start_secs - 0.0).abs() < 1e-6);
        assert!((slide_timings[0].end_secs - 4.35).abs() < 1e-6);
        assert!((slide_timings[0].duration_secs - 4.35).abs() < 1e-6);

        // Slide 1: [4.35, 7.70] (3.0s speech + 0.35s gap)
        assert!((slide_timings[1].start_secs - 4.35).abs() < 1e-6);
        assert!((slide_timings[1].end_secs - 7.70).abs() < 1e-6);

        // Slide 2 (last): [7.70, 10.20] (2.5s speech, no trailing gap)
        assert!((slide_timings[2].start_secs - 7.70).abs() < 1e-6);
        assert!((slide_timings[2].end_secs - 10.20).abs() < 1e-6);
        assert!((total - 10.20).abs() < 1e-6);

        // Subtitles must be non-empty, monotonic, and strictly bounded inside their slide's speech window
        // (never bleeding into the 0.35s inter-slide pause or the next slide).
        assert!(subtitles.len() >= 3);
        for cue in &subtitles {
            assert!(cue.end_secs > cue.start_secs);
            let in_slide0 = cue.start_secs >= -1e-6 && cue.end_secs <= 4.0 + 1e-6;
            let in_slide1 = cue.start_secs >= 4.35 - 1e-6 && cue.end_secs <= 7.35 + 1e-6;
            let in_slide2 = cue.start_secs >= 7.70 - 1e-6 && cue.end_secs <= 10.20 + 1e-6;
            assert!(
                in_slide0 || in_slide1 || in_slide2,
                "subtitle cue {:?} bled outside its slide speech window!",
                cue
            );
        }
    }

    #[tokio::test]
    async fn generate_tts_audio_errors_when_cit_voice_studio_unreachable() {
        // Bind an ephemeral localhost port and drop immediately so connection is guaranteed refused.
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind ephemeral port");
        let dead_port = listener.local_addr().unwrap().port();
        drop(listener);

        let unique_dir =
            std::env::temp_dir().join(format!("ays_cit_unreachable_{}", Uuid::new_v4()));
        let wav_path = unique_dir.join("narration.wav");

        let mut settings = AppSettings::default();
        settings.cit_voice_url = format!("http://127.0.0.1:{dead_port}");
        let slides = vec![SlideSpec {
            heading: "Slide 1".to_string(),
            bullets: vec!["Nội dung".to_string()],
            code_snippet: None,
            narration: String::new(),
            tts_narration: String::new(),
        }];
        let logger = AppLogger::new(crate::logger::LogBuffer::with_capacity(32), None);

        let res = generate_tts_audio(
            &settings,
            "Xin chào các bạn đến với bài học hôm nay.",
            &slides,
            &unique_dir,
            &wav_path,
            &logger,
        )
        .await;

        assert!(
            res.is_err(),
            "generate_tts_audio MUST fail when CIT Voice Studio is unreachable (no SAPI/silence fallback)"
        );
        let err_msg = res.unwrap_err().to_string();
        assert!(
            err_msg.contains("CIT Voice Studio chưa chạy"),
            "expected actionable Vietnamese error, got: {err_msg}"
        );
        assert!(
            !wav_path.exists(),
            "no fallback WAV file should be created when CIT Voice Studio is unreachable"
        );

        let _ = fs::remove_dir_all(&unique_dir);
    }

    #[test]
    fn parse_cit_subtitles_response_extracts_audio_sample_rate_and_cues() {
        let raw = r#"{
            "audio_base64": "UklGRiQAAABXQVZFZm10IBAAAAABAAEA",
            "format": "wav",
            "sample_rate": 24000,
            "duration_seconds": 3.42,
            "cues": [
                {"start": 0.0, "end": 1.65, "text": "Xin chào các bạn đến với kênh công nghệ."},
                {"start": 1.65, "end": 3.42, "text": "Hôm nay chúng ta sẽ tìm hiểu về Rust."}
            ]
        }"#;

        let parsed: CitSubtitlesResponse =
            serde_json::from_str(raw).expect("CitSubtitlesResponse should parse cleanly");
        assert_eq!(parsed.audio_base64, "UklGRiQAAABXQVZFZm10IBAAAAABAAEA");
        assert_eq!(parsed.format.as_deref(), Some("wav"));
        assert_eq!(parsed.sample_rate, Some(24_000));
        assert!((parsed.duration_seconds.unwrap() - 3.42).abs() < 1e-6);
        assert_eq!(parsed.cues.len(), 2);
        assert_eq!(
            parsed.cues[0].text,
            "Xin chào các bạn đến với kênh công nghệ."
        );
        assert!((parsed.cues[1].start - 1.65).abs() < 1e-6);
        assert!((parsed.cues[1].end - 3.42).abs() < 1e-6);

        let decoded = base64::engine::general_purpose::STANDARD
            .decode(&parsed.audio_base64)
            .expect("audio_base64 should decode");
        assert!(is_riff_wav_bytes(&decoded));
    }

    #[test]
    fn build_timed_cues_from_cit_cues_shifts_real_cues_across_slides_with_gaps() {
        let segments = vec![
            "Câu một. Câu hai.".to_string(),
            "Câu ba.".to_string(),
            "Câu bốn.".to_string(),
        ];
        let durations = vec![4.0, 3.0, 2.5];
        let raw_cues = vec![
            vec![
                CitRawCue {
                    start: 0.0,
                    end: 1.8,
                    text: "Câu một.".to_string(),
                },
                CitRawCue {
                    start: 1.8,
                    end: 4.2, // intentionally slightly over 4.0 to test clamping
                    text: "Câu hai.".to_string(),
                },
            ],
            vec![CitRawCue {
                start: 0.05,
                end: 2.95,
                text: "Câu ba.".to_string(),
            }],
            vec![CitRawCue {
                start: 0.0,
                end: 2.5,
                text: "Câu bốn.".to_string(),
            }],
        ];

        let (slide_timings, subtitles, total) =
            build_timed_cues_from_cit_cues(&segments, &durations, &raw_cues, SLIDE_GAP_SECS);

        assert_eq!(slide_timings.len(), 3);
        assert!((slide_timings[0].start_secs - 0.0).abs() < 1e-6);
        assert!((slide_timings[0].end_secs - 4.35).abs() < 1e-6);
        assert!((slide_timings[1].start_secs - 4.35).abs() < 1e-6);
        assert!((slide_timings[1].end_secs - 7.70).abs() < 1e-6);
        assert!((slide_timings[2].start_secs - 7.70).abs() < 1e-6);
        assert!((slide_timings[2].end_secs - 10.20).abs() < 1e-6);
        assert!((total - 10.20).abs() < 1e-6);

        assert_eq!(subtitles.len(), 4);
        // Slide 0 cues: [0.0, 1.8] and [1.8, 4.0] (clamped to speech_end = 4.0)
        assert!((subtitles[0].start_secs - 0.0).abs() < 1e-6);
        assert!((subtitles[0].end_secs - 1.8).abs() < 1e-6);
        assert_eq!(subtitles[0].text, "Câu một.");
        assert!((subtitles[1].start_secs - 1.8).abs() < 1e-6);
        assert!((subtitles[1].end_secs - 4.0).abs() < 1e-6);
        assert_eq!(subtitles[1].text, "Câu hai.");

        // Slide 1 cue shifted by 4.35s: [4.40, 7.30]
        assert!((subtitles[2].start_secs - 4.40).abs() < 1e-6);
        assert!((subtitles[2].end_secs - 7.30).abs() < 1e-6);
        assert_eq!(subtitles[2].text, "Câu ba.");

        // Slide 2 cue shifted by 7.70s: [7.70, 10.20]
        assert!((subtitles[3].start_secs - 7.70).abs() < 1e-6);
        assert!((subtitles[3].end_secs - 10.20).abs() < 1e-6);
        assert_eq!(subtitles[3].text, "Câu bốn.");
    }

    #[test]
    fn format_srt_produces_valid_subrip_blocks() {
        let cues = vec![
            TimedSubtitleCue {
                start_secs: 0.0,
                end_secs: 2.345,
                text: "Xin chào các bạn.".to_string(),
            },
            TimedSubtitleCue {
                start_secs: 65.5,
                end_secs: 3661.999,
                text: "Rust biên dịch trực tiếp ra mã máy.".to_string(),
            },
        ];
        let srt = format_srt(&cues);
        let expected = concat!(
            "1\n",
            "00:00:00,000 --> 00:00:02,345\n",
            "Xin chào các bạn.\n\n",
            "2\n",
            "00:01:05,500 --> 01:01:01,999\n",
            "Rust biên dịch trực tiếp ra mã máy.\n\n",
        );
        assert_eq!(srt, expected);
    }

    #[test]
    fn cit_health_supports_vietnamese_handles_vieneu_supertonic_and_kokoro() {
        // VieNeu-TTS v3 Turbo: empty languages list -> true
        let vieneu: CitHealthResponse = serde_json::from_str(
            r#"{"status":"ok","engine":"VieNeu-TTS v3 Turbo","sample_rate":48000,"languages":[]}"#,
        )
        .unwrap();
        assert!(cit_health_supports_vietnamese(&vieneu));

        // Supertonic 3 (object entries containing code "vi") -> true
        let supertonic: CitHealthResponse = serde_json::from_str(
            r#"{"status":"ok","engine":"Supertonic 3","sample_rate":24000,"languages":[{"code":"en","name":"English"},{"code":"vi","name":"Vietnamese"}]}"#,
        )
        .unwrap();
        assert!(cit_health_supports_vietnamese(&supertonic));

        // String array containing "vi" -> true
        let string_vi: CitHealthResponse =
            serde_json::from_str(r#"{"status":"ok","engine":"MultiTTS","languages":["en","vi"]}"#)
                .unwrap();
        assert!(cit_health_supports_vietnamese(&string_vi));

        // Kokoro-82M (non-empty languages without "vi") -> false
        let kokoro: CitHealthResponse = serde_json::from_str(
            r#"{"status":"ok","engine":"Kokoro-82M","sample_rate":24000,"languages":[{"code":"en","name":"English"},{"code":"fr","name":"French"}]}"#,
        )
        .unwrap();
        assert!(!cit_health_supports_vietnamese(&kokoro));
    }

    #[test]
    fn build_remotion_still_args_contains_expected_flags() {
        let out = Path::new("output/plan-1/ep_01_thumbnail.png");
        let props = Path::new("output/plan-1/_tmp_ep01/thumbnail_props.json");
        let args = build_remotion_still_args(REMOTION_THUMBNAIL_COMPOSITION_ID, out, props);

        assert_eq!(args[0], "remotion");
        assert_eq!(args[1], "still");
        assert_eq!(args[2], "EpisodeThumbnail");
        assert_eq!(args[3], out.to_string_lossy());
        assert!(args.iter().any(|a| a == &format!("--props={}", props.to_string_lossy())));
        assert!(args.iter().any(|a| a == "--image-format=png"));
        assert!(args.iter().any(|a| a == "--overwrite"));
    }

    #[test]
    fn is_strict_agy_pass2_mode_only_true_for_cli_with_video_pass_enabled() {
        let mut settings = AppSettings::default();

        settings.gemini_backend = GeminiBackend::ApiKey;
        settings.cli_enable_video_pass = false;
        assert!(!is_strict_agy_pass2_mode(&settings));

        settings.gemini_backend = GeminiBackend::ApiKey;
        settings.cli_enable_video_pass = true;
        assert!(!is_strict_agy_pass2_mode(&settings));

        settings.gemini_backend = GeminiBackend::Cli;
        settings.cli_enable_video_pass = false;
        assert!(!is_strict_agy_pass2_mode(&settings));

        settings.gemini_backend = GeminiBackend::Cli;
        settings.cli_enable_video_pass = true;
        assert!(is_strict_agy_pass2_mode(&settings));
    }

    #[tokio::test]
    async fn retry_agy_pass2_succeeds_on_attempt_1_2_or_3_without_extra_calls() {
        for succeed_on in 1..=AGY_PASS2_MAX_ATTEMPTS {
            let logger = AppLogger::default();
            let mut calls = 0usize;
            let res = retry_agy_pass2(
                AGY_PASS2_MAX_ATTEMPTS,
                Duration::ZERO,
                &logger,
                |attempt| {
                    calls += 1;
                    async move {
                        if attempt == succeed_on {
                            Ok(())
                        } else {
                            Err(anyhow!("transient failure on attempt {attempt}"))
                        }
                    }
                },
            )
            .await;

            assert!(res.is_ok(), "expected success on attempt {succeed_on}");
            assert_eq!(
                calls, succeed_on,
                "should stop immediately once attempt {succeed_on} succeeds"
            );
        }
    }

    #[tokio::test]
    async fn retry_agy_pass2_stops_after_three_failed_attempts_and_returns_last_error() {
        let logger = AppLogger::default();
        let mut calls = 0usize;

        let res = retry_agy_pass2(
            AGY_PASS2_MAX_ATTEMPTS,
            Duration::ZERO,
            &logger,
            |attempt| {
                calls += 1;
                async move { Err(anyhow!("tsc error #{attempt}")) }
            },
        )
        .await;

        assert_eq!(calls, AGY_PASS2_MAX_ATTEMPTS);
        assert_eq!(AGY_PASS2_MAX_ATTEMPTS, 3);
        let err_msg = res.expect_err("must return Err after 3 failed attempts").to_string();
        assert!(
            err_msg.contains("tsc error #3"),
            "error should include the last attempt's error, got: {err_msg}"
        );
        assert!(
            err_msg.contains("không fallback sang AutoEpisodeVideo"),
            "error should state no fallback to AutoEpisodeVideo, got: {err_msg}"
        );

        let entries = logger.buffer().entries();
        assert!(
            entries.iter().any(|e| {
                e.stage == "Video/AgyPass2"
                    && e.message.contains("thất bại sau 3 lần thử")
                    && e.message.contains("không fallback sang AutoEpisodeVideo")
            }),
            "logger should record final failure message"
        );
    }

    #[test]
    fn cleanup_work_dir_after_mp4_preserves_work_dir_when_mp4_missing_or_empty() {
        let base_dir = std::env::temp_dir().join(format!(
            "auto_yt_cleanup_preserve_{}",
            Uuid::new_v4().simple()
        ));
        let work_dir = base_dir.join("_tmp_ep_01");
        fs::create_dir_all(&work_dir).unwrap();
        let temp_wav = work_dir.join("slide_001.wav");
        fs::write(&temp_wav, b"RIFFfakewav").unwrap();

        let missing_mp4 = base_dir.join("ep_01_missing.mp4");
        let logger = AppLogger::default();
        assert!(
            !cleanup_work_dir_after_mp4(&work_dir, &missing_mp4, &logger),
            "cleanup must not run when MP4 does not exist"
        );
        assert!(work_dir.is_dir(), "work_dir must remain intact");
        assert!(temp_wav.is_file(), "temp WAV must remain intact");

        let empty_mp4 = base_dir.join("ep_01_empty.mp4");
        fs::write(&empty_mp4, b"").unwrap();
        assert!(
            !cleanup_work_dir_after_mp4(&work_dir, &empty_mp4, &logger),
            "cleanup must not run when MP4 is 0 bytes"
        );
        assert!(work_dir.is_dir(), "work_dir must remain intact for 0-byte MP4");
        assert!(temp_wav.is_file(), "temp WAV must remain intact for 0-byte MP4");

        let _ = fs::remove_dir_all(&base_dir);
    }

    #[test]
    fn cleanup_work_dir_after_mp4_deletes_work_dir_and_temp_wavs_when_mp4_valid() {
        let base_dir = std::env::temp_dir().join(format!(
            "auto_yt_cleanup_delete_{}",
            Uuid::new_v4().simple()
        ));
        let work_dir = base_dir.join("_tmp_ep_02");
        fs::create_dir_all(&work_dir).unwrap();
        let temp_wav = work_dir.join("slide_001.wav");
        let narration_wav = work_dir.join("narration.wav");
        fs::write(&temp_wav, b"RIFFfakewav1").unwrap();
        fs::write(&narration_wav, b"RIFFfakewav2").unwrap();

        let valid_mp4 = base_dir.join("ep_02.mp4");
        fs::write(&valid_mp4, b"ftypmp42validbytes").unwrap();

        let logger = AppLogger::default();
        assert!(
            cleanup_work_dir_after_mp4(&work_dir, &valid_mp4, &logger),
            "cleanup must run once a valid non-empty MP4 exists"
        );
        assert!(!work_dir.exists(), "work_dir should be removed after valid MP4");
        assert!(!temp_wav.exists(), "temp WAV should be removed with work_dir");
        assert!(valid_mp4.is_file(), "final MP4 must remain untouched");

        let _ = fs::remove_dir_all(&base_dir);
    }

    #[test]
    fn cleanup_episode_temp_artifacts_guards_remotion_public_audio_dir() {
        let base_dir = std::env::temp_dir().join(format!(
            "auto_yt_cleanup_public_{}",
            Uuid::new_v4().simple()
        ));
        let work_dir = base_dir.join("_tmp_ep_03");
        let public_audio_dir = base_dir.join("public_audio");
        fs::create_dir_all(&work_dir).unwrap();
        fs::create_dir_all(&public_audio_dir).unwrap();

        let ep3_wav = public_audio_dir.join("ep_03_abcdef.wav");
        let ep4_wav = public_audio_dir.join("ep_04_other.wav");
        fs::write(&ep3_wav, b"RIFFep3").unwrap();
        fs::write(&ep4_wav, b"RIFFep4").unwrap();

        let missing_mp4 = base_dir.join("ep_03.mp4");
        assert!(!cleanup_episode_temp_artifacts(
            &work_dir,
            &missing_mp4,
            Some(&public_audio_dir),
            3
        ));
        assert!(ep3_wav.is_file(), "public WAV must not be deleted before valid MP4");
        assert!(work_dir.is_dir(), "work_dir must not be deleted before valid MP4");

        fs::write(&missing_mp4, b"ftypmp42valid").unwrap();
        assert!(cleanup_episode_temp_artifacts(
            &work_dir,
            &missing_mp4,
            Some(&public_audio_dir),
            3
        ));
        assert!(!ep3_wav.exists(), "matching episode public WAV should be deleted");
        assert!(ep4_wav.is_file(), "other episode public WAV must not be deleted");
        assert!(!work_dir.exists(), "work_dir should be deleted");

        let _ = fs::remove_dir_all(&base_dir);
    }

    #[test]
    fn build_agy_video_pass2_prompt_enforces_sentence_choreography_and_clean_canvas() {
        let settings = AppSettings::default();
        let meta_path = Path::new("output/plan-1/ep_01_metadata.json");
        let prompt = build_agy_video_pass2_prompt(
            &settings,
            meta_path,
            "audio/AutoEpisode/ep_01_test.wav",
            180.25,
        );

        // Mandatory TypeScript / Remotion requirements
        assert!(prompt.contains("export const GeneratedEpisode: React.FC<AutoEpisodeProps>"));
        assert!(prompt.contains("staticFile(props.audioPath)"));
        assert!(prompt.contains("npx tsc --noEmit"));
        assert!(prompt.contains("src/AutoEpisodeVideo/GeneratedEpisode.tsx"));
        assert!(prompt.contains("audio/AutoEpisode/ep_01_test.wav"));
        assert!(prompt.contains("180.25"));

        // 1:1 micro-scene cuts synced to slide_timings & slides[i].narration
        assert!(prompt.contains("slide_timings[i]"));
        assert!(prompt.contains("slides[i].narration"));
        assert!(prompt.contains("3–7 giây"));

        // Sentence-by-sentence kinetic choreography using subtitles as timing triggers
        assert!(prompt.contains("props.subtitles"));
        assert!(prompt.contains("word/sentence timing triggers"));
        assert!(prompt.contains("frame >= Math.round(cue.startSecs * fps)"));
        assert!(prompt.contains("strokeDashoffset"));
        assert!(prompt.contains("SfxTrack"));

        // Clean Canvas with zero contradiction (no bottom subtitle bar instruction)
        assert!(prompt.contains("TUYỆT ĐỐI KHÔNG render thanh phụ đề"));
        assert!(prompt.contains("2px"));
        assert!(
            !prompt.contains("cho phụ đề tiếng Việt 1 dòng"),
            "Pass 2 prompt must not contradict Clean Canvas by asking for a 1-line bottom subtitle bar"
        );
    }

    #[test]
    fn resolve_slide_narrations_separates_display_and_phonetic_tts_with_fallbacks() {
        let slides = vec![
            SlideSpec {
                heading: "C++ vs Rust".to_string(),
                bullets: vec![],
                code_snippet: None,
                narration: "  C++ rất nhanh nhưng Rust an toàn bộ nhớ hơn.  ".to_string(),
                tts_narration: "  Xi cộng cộng rất nhanh, nhưng Rớt an toàn bộ nhớ hơn.  "
                    .to_string(),
            },
            SlideSpec {
                heading: "SQL Index".to_string(),
                bullets: vec![],
                code_snippet: None,
                narration: "Truy vấn SQL dùng B-Tree index.".to_string(),
                tts_narration: "   ".to_string(),
            },
            SlideSpec {
                heading: "Chỉ có TTS".to_string(),
                bullets: vec![],
                code_snippet: None,
                narration: String::new(),
                tts_narration: "Chỉ có bản phiên âm Két.".to_string(),
            },
            SlideSpec {
                heading: "  Heading dự phòng  ".to_string(),
                bullets: vec![],
                code_snippet: None,
                narration: String::new(),
                tts_narration: String::new(),
            },
        ];

        let resolved = resolve_slide_narrations("ignored top-level narration", &slides);
        assert_eq!(resolved.len(), 4);

        // Slide 0: dual display vs phonetic TTS kept strictly separate
        assert_eq!(
            resolved[0].display_text,
            "C++ rất nhanh nhưng Rust an toàn bộ nhớ hơn."
        );
        assert_eq!(
            resolved[0].tts_text,
            "Xi cộng cộng rất nhanh, nhưng Rớt an toàn bộ nhớ hơn."
        );

        // Slide 1: empty tts_narration falls back to display_text
        assert_eq!(resolved[1].display_text, "Truy vấn SQL dùng B-Tree index.");
        assert_eq!(resolved[1].tts_text, "Truy vấn SQL dùng B-Tree index.");

        // Slide 2: empty narration falls back to tts_narration for display_text
        assert_eq!(resolved[2].display_text, "Chỉ có bản phiên âm Két.");
        assert_eq!(resolved[2].tts_text, "Chỉ có bản phiên âm Két.");

        // Slide 3: both empty falls back to trimmed heading
        assert_eq!(resolved[3].display_text, "Heading dự phòng");
        assert_eq!(resolved[3].tts_text, "Heading dự phòng");
    }

    #[test]
    fn remap_cues_to_display_text_preserves_exact_timestamps_across_single_and_multi_cues() {
        // 1-cue slide
        let single_tts = vec![TimedSubtitleCue {
            start_secs: 1.25,
            end_secs: 4.80,
            text: "Xi cộng cộng và Rớt đều biên dịch ra mã máy.".to_string(),
        }];
        let single_display = "C++ và Rust đều biên dịch ra mã máy.";
        let remapped_single = remap_cues_to_display_text(&single_tts, single_display);
        assert_eq!(remapped_single.len(), 1);
        assert!((remapped_single[0].start_secs - 1.25).abs() < 1e-9);
        assert!((remapped_single[0].end_secs - 4.80).abs() < 1e-9);
        assert_eq!(remapped_single[0].text, single_display);

        // Multi-cue slide: exact timestamps preserved, clean tech terms restored, no split words
        let multi_tts = vec![
            TimedSubtitleCue {
                start_secs: 5.15,
                end_secs: 7.40,
                text: "Xi cộng cộng rất nhanh khi tối ưu bộ nhớ.".to_string(),
            },
            TimedSubtitleCue {
                start_secs: 7.40,
                end_secs: 10.65,
                text: "Rớt và ét kiu eo giúp hệ thống vận hành bền bỉ hơn nhiều.".to_string(),
            },
        ];
        let multi_display =
            "C++ rất nhanh khi tối ưu bộ nhớ. Rust và SQL giúp hệ thống vận hành bền bỉ hơn nhiều.";
        let remapped_multi = remap_cues_to_display_text(&multi_tts, multi_display);

        assert_eq!(remapped_multi.len(), 2);
        assert!((remapped_multi[0].start_secs - 5.15).abs() < 1e-9);
        assert!((remapped_multi[0].end_secs - 7.40).abs() < 1e-9);
        assert!((remapped_multi[1].start_secs - 7.40).abs() < 1e-9);
        assert!((remapped_multi[1].end_secs - 10.65).abs() < 1e-9);

        assert_eq!(remapped_multi[0].text, "C++ rất nhanh khi tối ưu bộ nhớ.");
        assert_eq!(
            remapped_multi[1].text,
            "Rust và SQL giúp hệ thống vận hành bền bỉ hơn nhiều."
        );

        // Rejoining words must match display_text verbatim (no words dropped or cut in half)
        let rejoined = remapped_multi
            .iter()
            .map(|c| c.text.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        assert_eq!(rejoined, multi_display);

        // Identical text or empty display_text returns cues untouched
        let unchanged_empty = remap_cues_to_display_text(&multi_tts, "   ");
        assert_eq!(unchanged_empty, multi_tts);
        let unchanged_same = remap_cues_to_display_text(
            &multi_tts,
            "Xi cộng cộng rất nhanh khi tối ưu bộ nhớ. Rớt và ét kiu eo giúp hệ thống vận hành bền bỉ hơn nhiều.",
        );
        assert_eq!(unchanged_same, multi_tts);
    }

    #[test]
    fn build_timed_cues_from_cit_cues_remaps_phonetic_cit_cues_to_clean_display_text() {
        let display_segments = vec![
            "C++ rất nhanh. Rust và SQL cũng rất mạnh.".to_string(),
            "Cache giúp giảm tải cho Database.".to_string(),
        ];
        let durations = vec![4.5, 2.5];
        let raw_cues = vec![
            vec![
                CitRawCue {
                    start: 0.0,
                    end: 2.1,
                    text: "Xi cộng cộng rất nhanh.".to_string(),
                },
                CitRawCue {
                    start: 2.1,
                    end: 4.5,
                    text: "Rớt và ét kiu eo cũng rất mạnh.".to_string(),
                },
            ],
            vec![CitRawCue {
                start: 0.0,
                end: 2.5,
                text: "Két giúp giảm tải cho Đa ta bây.".to_string(),
            }],
        ];

        let (_slide_timings, subtitles, _total) = build_timed_cues_from_cit_cues(
            &display_segments,
            &durations,
            &raw_cues,
            SLIDE_GAP_SECS,
        );

        assert_eq!(subtitles.len(), 3);
        assert!((subtitles[0].start_secs - 0.0).abs() < 1e-6);
        assert!((subtitles[0].end_secs - 2.1).abs() < 1e-6);
        assert_eq!(subtitles[0].text, "C++ rất nhanh.");

        assert!((subtitles[1].start_secs - 2.1).abs() < 1e-6);
        assert!((subtitles[1].end_secs - 4.5).abs() < 1e-6);
        assert_eq!(subtitles[1].text, "Rust và SQL cũng rất mạnh.");

        // Slide 1 shifted by 4.5 + 0.35 = 4.85
        assert!((subtitles[2].start_secs - 4.85).abs() < 1e-6);
        assert!((subtitles[2].end_secs - 7.35).abs() < 1e-6);
        assert_eq!(subtitles[2].text, "Cache giúp giảm tải cho Database.");
    }

    #[test]
    fn slide_tts_cache_key_is_deterministic_and_invalidates_on_change() {
        let k1 = slide_tts_cache_key("Xin chào thế giới", Some("Hải Đăng"), 1.0);
        let k2 = slide_tts_cache_key("  Xin chào thế giới  ", Some("Hải Đăng"), 1.0);
        assert_eq!(k1, k2);
        assert_eq!(k1.len(), 16);

        let k_text = slide_tts_cache_key("Xin chào mọi người", Some("Hải Đăng"), 1.0);
        let k_voice = slide_tts_cache_key("Xin chào thế giới", Some("Minh Quân"), 1.0);
        let k_speed = slide_tts_cache_key("Xin chào thế giới", Some("Hải Đăng"), 1.15);
        assert_ne!(k1, k_text);
        assert_ne!(k1, k_voice);
        assert_ne!(k1, k_speed);
    }
}
