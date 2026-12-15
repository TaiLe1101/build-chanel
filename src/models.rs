use std::collections::BTreeMap;

use chrono::{Duration, Local, NaiveDate};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum VideoPrivacy {
    #[default]
    Private,
    Unlisted,
    Public,
}

impl VideoPrivacy {
    pub fn as_str(&self) -> &'static str {
        match self {
            VideoPrivacy::Private => "private",
            VideoPrivacy::Unlisted => "unlisted",
            VideoPrivacy::Public => "public",
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            VideoPrivacy::Private => "Private",
            VideoPrivacy::Unlisted => "Unlisted",
            VideoPrivacy::Public => "Public",
        }
    }

    pub fn all() -> &'static [VideoPrivacy] {
        &[
            VideoPrivacy::Private,
            VideoPrivacy::Unlisted,
            VideoPrivacy::Public,
        ]
    }
}

pub fn default_youtube_credentials_path() -> String {
    "data/credentials/yt-v3.json".to_string()
}

pub const DEFAULT_CIT_VOICE_URL: &str = "http://127.0.0.1:8001";

pub fn default_cit_voice_url() -> String {
    DEFAULT_CIT_VOICE_URL.to_string()
}

pub const DEFAULT_REDIS_URL: &str = "redis://127.0.0.1:6379";

pub fn default_redis_enabled() -> bool {
    true
}

pub fn default_redis_url() -> String {
    DEFAULT_REDIS_URL.to_string()
}

pub fn default_minimize_to_tray() -> bool {
    true
}

pub fn default_tts_speed() -> f32 {
    1.0
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TtsEngine {
    #[default]
    CitVoiceStudio,
}

impl<'de> Deserialize<'de> for TtsEngine {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        // Backward-compatible deserialization: any legacy value (e.g. "windows_sapi" / "WindowsSapi")
        // smoothly normalizes to the sole supported local engine: CitVoiceStudio.
        let _ = String::deserialize(deserializer)?;
        Ok(TtsEngine::CitVoiceStudio)
    }
}

impl TtsEngine {
    pub fn as_str(&self) -> &'static str {
        match self {
            TtsEngine::CitVoiceStudio => "cit_voice_studio",
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            TtsEngine::CitVoiceStudio => "CIT Voice Studio (Local — duy nhất)",
        }
    }

    pub fn all() -> &'static [TtsEngine] {
        &[TtsEngine::CitVoiceStudio]
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct CitVoiceInfo {
    pub id: String,
    pub name: String,
    pub description: String,
}

pub const DEFAULT_GEMINI_CLI_PATH: &str = "agy";

pub fn default_gemini_cli_path() -> String {
    DEFAULT_GEMINI_CLI_PATH.to_string()
}

pub const DEFAULT_CLI_SYSTEM_PROMPT_METADATA: &str = r#"Bạn là nhà sản xuất nội dung YouTube tech-explainer chuyên nghiệp (YouTube Tech-Explainer Producer).
Nhiệm vụ của bạn là tạo kế hoạch series và kịch bản chi tiết tiếng Việt sắc sảo, điềm tĩnh, giàu ẩn dụ kỹ thuật và tối ưu SEO.
QUY TẮC BẮT BUỘC:
- Chỉ trả về DUY NHẤT một đối tượng JSON hợp lệ khớp chính xác schema được yêu cầu.
- Không bọc markdown (```json), không giải thích thêm ngoài JSON, không gọi tool chỉnh sửa file."#;

pub fn default_cli_system_prompt_metadata() -> String {
    DEFAULT_CLI_SYSTEM_PROMPT_METADATA.to_string()
}

pub fn default_cli_enable_video_pass() -> bool {
    true
}

pub const DEFAULT_CLI_SYSTEM_PROMPT_VIDEO: &str = r#"Bạn là chuyên gia motion-graphics Remotion (TypeScript/React) theo phong cách Dark Engineering Whiteboard 16:9 (1920x1080 @ 30fps, nền #111318, bề mặt card #1B1F26, viền #323946, chữ #F8FAFC, nhấn #F5C04F / #D97757 / #F06464 / #84CC7A / #7EB6C9, font `Be Vietnam Pro` + `JetBrains Mono`).
Nhiệm vụ của bạn:
1. Đọc file metadata JSON tập phim được chỉ định (chứa `title`, `narration_script`, `slides`, `slide_timings`, `subtitles`, `audio_path`, `duration_secs`).
2. Chỉ chỉnh sửa DUY NHẤT file `src/AutoEpisodeVideo/GeneratedEpisode.tsx`.
3. Export `export const GeneratedEpisode: React.FC<AutoEpisodeProps>` (import `AutoEpisodeProps` từ `./AutoEpisodeVideo` và màu từ `./theme`), dùng `Audio` với `staticFile(props.audioPath)` khi `props.audioPath` không rỗng, biên dịch sạch không lỗi TypeScript (`npx tsc --noEmit`).
4. MOTION GRAPHICS LIÊN TỤC & KHÔNG MÀN HÌNH TĨNH (BẮT BUỘC):
   - Dựng đồ họa chuyển động phong phú, liên tục: spring animations, sơ đồ node & mũi tên SVG vẽ dần (`strokeDashoffset`), thẻ callout kinetic typography, bộ đếm số liệu count-up, spotlight highlight từng dòng code, biểu đồ so sánh, và camera pan/zoom mượt.
   - TUYỆT ĐỐI KHÔNG để màn hình đứng yên quá 2–3 giây.
5. ĐỒNG BỘ 1:1 THEO TỪNG CÂU NÓI (PHRASE-SYNCED CHOREOGRAPHY):
   - Cắt cảnh (`<Sequence>`) khớp chính xác 1:1 với `slide_timings[i]` (`startSecs` -> `endSecs`, nhịp nhanh 3–7 giây/micro-scene).
   - Bên trong mỗi micro-scene, dùng chính xác các mốc `subtitles[].startSecs` làm tín hiệu thời gian (timing/choreography cues) để bật node sơ đồ, vẽ connector, nhảy số liệu hoặc highlight dòng code đúng khoảnh khắc câu/từ khóa được đọc.
6. QUY TẮC KHUNG HÌNH SẠCH (CLEAN CANVAS — BẮT BUỘC):
   - TUYỆT ĐỐI KHÔNG render thanh phụ đề (subtitle bar) dưới đáy màn hình (`subtitles` chỉ dùng làm mốc thời gian kích hoạt chuyển động!), KHÔNG render thanh top bar, bộ đếm tập/slide (`EP 01 · 05/06`), timestamp (`02:41 / 03:18`), watermark tên kênh hay nhãn kicker metadata thừa.
   - Giữ toàn bộ canvas bảng trắng `1920x1080` sạch 100%, chỉ hiển thị trực tiếp các sơ đồ/visual minh họa căn giữa và duy nhất một thanh tiến trình mỏng `2px` ở sát mép dưới."#;

pub fn default_cli_system_prompt_video() -> String {
    DEFAULT_CLI_SYSTEM_PROMPT_VIDEO.to_string()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum GeminiBackend {
    ApiKey,
    #[default]
    Cli,
}

impl GeminiBackend {
    pub fn as_str(&self) -> &'static str {
        match self {
            GeminiBackend::ApiKey => "ApiKey",
            GeminiBackend::Cli => "Cli",
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            GeminiBackend::ApiKey => "Gemini REST API (API Key)",
            GeminiBackend::Cli => "Antigravity CLI (agy)",
        }
    }

    pub fn all() -> &'static [GeminiBackend] {
        &[GeminiBackend::ApiKey, GeminiBackend::Cli]
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    #[serde(default)]
    pub gemini_backend: GeminiBackend,
    #[serde(default = "default_gemini_cli_path")]
    pub gemini_cli_path: String,
    #[serde(default = "default_cli_system_prompt_metadata")]
    pub cli_system_prompt_metadata: String,
    #[serde(default = "default_cli_enable_video_pass")]
    pub cli_enable_video_pass: bool,
    #[serde(default = "default_cli_system_prompt_video")]
    pub cli_system_prompt_video: String,
    pub gemini_api_key: String,
    pub gemini_model: String,
    pub youtube_api_key: String,
    #[serde(default = "default_youtube_credentials_path")]
    pub youtube_credentials_path: String,
    pub youtube_client_id: String,
    pub youtube_client_secret: String,
    pub youtube_refresh_token: String,
    pub youtube_access_token: String,
    pub youtube_channel_name: String,
    pub default_privacy: VideoPrivacy,
    pub output_dir: String,
    pub ffmpeg_path: String,
    #[serde(default)]
    pub tts_engine: TtsEngine,
    #[serde(default = "default_cit_voice_url")]
    pub cit_voice_url: String,
    #[serde(default = "default_tts_speed")]
    pub tts_speed: f32,
    pub tts_voice: String,
    pub dry_run: bool,
    #[serde(default = "default_redis_enabled")]
    pub redis_enabled: bool,
    #[serde(default = "default_redis_url")]
    pub redis_url: String,
    #[serde(default)]
    pub redis_password: String,
    #[serde(default = "default_minimize_to_tray")]
    pub minimize_to_tray: bool,
    #[serde(default)]
    pub tiktok_client_key: String,
    #[serde(default)]
    pub tiktok_client_secret: String,
    #[serde(default)]
    pub tiktok_access_token: String,
    #[serde(default)]
    pub tiktok_refresh_token: String,
    #[serde(default)]
    pub tiktok_open_id: String,
    #[serde(default)]
    pub tiktok_display_name: String,
    #[serde(default)]
    pub tiktok_avatar_url: String,
    #[serde(default)]
    pub tiktok_auto_publish: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            gemini_backend: GeminiBackend::Cli,
            gemini_cli_path: default_gemini_cli_path(),
            cli_system_prompt_metadata: default_cli_system_prompt_metadata(),
            cli_enable_video_pass: default_cli_enable_video_pass(),
            cli_system_prompt_video: default_cli_system_prompt_video(),
            gemini_api_key: String::new(),
            gemini_model: String::new(),
            youtube_api_key: String::new(),
            youtube_credentials_path: default_youtube_credentials_path(),
            youtube_client_id: String::new(),
            youtube_client_secret: String::new(),
            youtube_refresh_token: String::new(),
            youtube_access_token: String::new(),
            youtube_channel_name: String::new(),
            default_privacy: VideoPrivacy::Private,
            output_dir: "output".to_string(),
            ffmpeg_path: "ffmpeg".to_string(),
            tts_engine: TtsEngine::CitVoiceStudio,
            cit_voice_url: default_cit_voice_url(),
            tts_speed: default_tts_speed(),
            tts_voice: "Hải Đăng".to_string(),
            dry_run: true,
            redis_enabled: default_redis_enabled(),
            redis_url: default_redis_url(),
            redis_password: String::new(),
            minimize_to_tray: default_minimize_to_tray(),
            tiktok_client_key: String::new(),
            tiktok_client_secret: String::new(),
            tiktok_access_token: String::new(),
            tiktok_refresh_token: String::new(),
            tiktok_open_id: String::new(),
            tiktok_display_name: String::new(),
            tiktok_avatar_url: String::new(),
            tiktok_auto_publish: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct GeminiModelInfo {
    pub id: String,
    pub display_name: String,
    pub description: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct GeminiModelCache {
    pub models: Vec<GeminiModelInfo>,
    pub fetched_at: String,
}

impl AppSettings {
    pub fn has_gemini_key(&self) -> bool {
        !self.gemini_api_key.trim().is_empty()
    }

    pub fn has_gemini_configured(&self) -> bool {
        !self.gemini_cli_path.trim().is_empty()
    }

    pub fn has_youtube_oauth(&self) -> bool {
        !self.youtube_refresh_token.trim().is_empty()
            || !self.youtube_access_token.trim().is_empty()
    }

    pub fn has_tiktok_oauth(&self) -> bool {
        !self.tiktok_refresh_token.trim().is_empty()
            || !self.tiktok_access_token.trim().is_empty()
    }

    pub fn has_tiktok_credentials(&self) -> bool {
        !self.tiktok_client_key.trim().is_empty() && !self.tiktok_client_secret.trim().is_empty()
    }
}

pub const DEFAULT_PUBLISH_TIME: &str = "19:00";

pub fn default_publish_time() -> String {
    DEFAULT_PUBLISH_TIME.to_string()
}

/// Validates and normalizes a 24-hour `HH:MM` time string (e.g. `"9:5"` -> `Some("09:05")`).
/// Returns `None` if the input is not a valid `00:00`..=`23:59` time.
pub fn normalize_hh_mm(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    let (h_str, m_str) = trimmed.split_once(':')?;
    if h_str.is_empty()
        || h_str.len() > 2
        || m_str.is_empty()
        || m_str.len() > 2
        || !h_str.bytes().all(|b| b.is_ascii_digit())
        || !m_str.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let hour: u32 = h_str.parse().ok()?;
    let minute: u32 = m_str.parse().ok()?;
    if hour > 23 || minute > 59 {
        return None;
    }
    Some(format!("{hour:02}:{minute:02}"))
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PlanRequest {
    pub topic: String,
    pub min_episodes: usize,
    pub min_duration_mins: u32,
    pub max_duration_mins: u32,
    pub episodes_per_day: u32,
    #[serde(default)]
    pub start_date: String,
    #[serde(default = "default_publish_time")]
    pub default_publish_time: String,
    pub language: String,
    pub extra_instructions: String,
}

impl Default for PlanRequest {
    fn default() -> Self {
        Self {
            topic: String::new(),
            min_episodes: 30,
            min_duration_mins: 3,
            max_duration_mins: 5,
            episodes_per_day: 1,
            start_date: String::new(),
            default_publish_time: default_publish_time(),
            language: "Vietnamese".to_string(),
            extra_instructions: String::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum EpisodeStatus {
    #[default]
    Planned,
    GeneratingScript,
    GeneratingAudio,
    RenderingVideo,
    VideoReady,
    Uploading,
    Published,
    Failed,
}

impl EpisodeStatus {
    pub fn is_in_progress(&self) -> bool {
        matches!(
            self,
            EpisodeStatus::GeneratingScript
                | EpisodeStatus::GeneratingAudio
                | EpisodeStatus::RenderingVideo
                | EpisodeStatus::Uploading
        )
    }

    pub fn label(&self) -> &'static str {
        match self {
            EpisodeStatus::Planned => "Planned",
            EpisodeStatus::GeneratingScript => "Scripting",
            EpisodeStatus::GeneratingAudio => "Audio TTS",
            EpisodeStatus::RenderingVideo => "Rendering",
            EpisodeStatus::VideoReady => "Đã tạo video",
            EpisodeStatus::Uploading => "Uploading",
            EpisodeStatus::Published => "Published",
            EpisodeStatus::Failed => "Failed",
        }
    }
}

/// A single visual slide rendered into the final video.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct SlideSpec {
    pub heading: String,
    #[serde(default)]
    pub bullets: Vec<String>,
    #[serde(default)]
    pub code_snippet: Option<String>,
    /// Exact Vietnamese spoken narration displayed on screen / `.srt` subtitles
    /// (preserves proper technical spelling like `C++`, `Rust`, `Cache`, `SQL`).
    /// Empty for legacy episodes that only have an episode-level `narration_script`.
    #[serde(default)]
    pub narration: String,
    /// Phonetic Vietnamese narration optimized for local TTS pronunciation
    /// (e.g. `Xi cộng cộng`, `Rớt`, `Két`). Used only for TTS audio synthesis,
    /// never shown on screen or subtitles.
    #[serde(default)]
    pub tts_narration: String,
}

/// Target video aspect ratio(s) to render for an episode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum EpisodeVideoFormat {
    #[default]
    Landscape16x9,
    Portrait9x16,
    Both,
}

impl EpisodeVideoFormat {
    pub fn as_db_str(&self) -> &'static str {
        match self {
            EpisodeVideoFormat::Landscape16x9 => "16x9",
            EpisodeVideoFormat::Portrait9x16 => "9x16",
            EpisodeVideoFormat::Both => "both",
        }
    }

    pub fn from_db_str(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "9x16" | "9:16" | "portrait9x16" | "vertical" => EpisodeVideoFormat::Portrait9x16,
            "both" | "16x9+9x16" => EpisodeVideoFormat::Both,
            _ => EpisodeVideoFormat::Landscape16x9,
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            EpisodeVideoFormat::Landscape16x9 => "16:9 (YouTube ngang)",
            EpisodeVideoFormat::Portrait9x16 => "9:16 (TikTok / Shorts)",
            EpisodeVideoFormat::Both => "Cả 2 (16:9 + 9:16)",
        }
    }

    pub fn short_label(&self) -> &'static str {
        match self {
            EpisodeVideoFormat::Landscape16x9 => "16:9",
            EpisodeVideoFormat::Portrait9x16 => "9:16",
            EpisodeVideoFormat::Both => "16:9 + 9:16",
        }
    }

    pub fn all() -> &'static [EpisodeVideoFormat] {
        &[
            EpisodeVideoFormat::Landscape16x9,
            EpisodeVideoFormat::Portrait9x16,
            EpisodeVideoFormat::Both,
        ]
    }

    pub fn includes_16x9(&self) -> bool {
        matches!(
            self,
            EpisodeVideoFormat::Landscape16x9 | EpisodeVideoFormat::Both
        )
    }

    pub fn includes_9x16(&self) -> bool {
        matches!(
            self,
            EpisodeVideoFormat::Portrait9x16 | EpisodeVideoFormat::Both
        )
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Episode {
    pub id: String,
    pub index: usize,
    pub title: String,
    pub description: String,
    pub tags: Vec<String>,
    pub content_outline: String,
    pub narration_script: String,
    #[serde(default)]
    pub slides: Vec<SlideSpec>,
    pub target_duration_mins: f32,
    pub scheduled_date: String,
    #[serde(default = "default_publish_time")]
    pub scheduled_time: String,
    pub status: EpisodeStatus,
    #[serde(default)]
    pub video_format: EpisodeVideoFormat,
    pub video_path: Option<String>,
    #[serde(default)]
    pub vertical_video_path: Option<String>,
    #[serde(default)]
    pub thumbnail_path: Option<String>,
    pub youtube_video_id: Option<String>,
    pub youtube_url: Option<String>,
    pub published_at: Option<String>,
    #[serde(default)]
    pub tiktok_publish_id: Option<String>,
    #[serde(default)]
    pub tiktok_published_at: Option<String>,
    pub error_message: Option<String>,
}

impl Default for Episode {
    fn default() -> Self {
        Self {
            id: Uuid::new_v4().to_string(),
            index: 1,
            title: String::new(),
            description: String::new(),
            tags: Vec::new(),
            content_outline: String::new(),
            narration_script: String::new(),
            slides: Vec::new(),
            target_duration_mins: 4.0,
            scheduled_date: Local::now().format("%Y-%m-%d").to_string(),
            scheduled_time: default_publish_time(),
            status: EpisodeStatus::Planned,
            video_format: EpisodeVideoFormat::Landscape16x9,
            video_path: None,
            vertical_video_path: None,
            thumbnail_path: None,
            youtube_video_id: None,
            youtube_url: None,
            published_at: None,
            tiktok_publish_id: None,
            tiktok_published_at: None,
            error_message: None,
        }
    }
}

impl Episode {
    pub fn effective_scheduled_time(&self) -> String {
        normalize_hh_mm(&self.scheduled_time).unwrap_or_else(default_publish_time)
    }

    pub fn scheduled_display(&self) -> String {
        let date = self.scheduled_date.trim();
        let time = self.effective_scheduled_time();
        if date.is_empty() {
            time
        } else {
            format!("{date} {time}")
        }
    }

    /// Returns `true` iff `content_outline` already has non-empty content.
    pub fn has_content_outline(&self) -> bool {
        !self.content_outline.trim().is_empty()
    }

    /// Returns `true` iff `narration_script` already has non-empty content so the pipeline
    /// can reuse it directly without calling AI again.
    pub fn has_generated_content(&self) -> bool {
        !self.narration_script.trim().is_empty()
    }

    /// Returns `true` iff `video_path` points to an existing non-empty file on disk.
    pub fn has_existing_video(&self) -> bool {
        let Some(raw) = self.video_path.as_deref() else {
            return false;
        };
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return false;
        }
        let path = std::path::Path::new(trimmed);
        path.is_file() && std::fs::metadata(path).map(|m| m.len() > 0).unwrap_or(false)
    }

    /// Returns `true` iff `vertical_video_path` (9:16) points to an existing non-empty file on disk.
    pub fn has_existing_vertical_video(&self) -> bool {
        let Some(raw) = self.vertical_video_path.as_deref() else {
            return false;
        };
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return false;
        }
        let path = std::path::Path::new(trimmed);
        path.is_file() && std::fs::metadata(path).map(|m| m.len() > 0).unwrap_or(false)
    }

    /// Returns `true` iff any rendered video (16:9 or 9:16) exists on disk.
    pub fn has_any_existing_video(&self) -> bool {
        self.has_existing_video() || self.has_existing_vertical_video()
    }

    /// Returns `true` iff all video format(s) requested by `self.video_format` exist on disk.
    pub fn has_required_videos(&self) -> bool {
        let ok_16x9 = !self.video_format.includes_16x9() || self.has_existing_video();
        let ok_9x16 = !self.video_format.includes_9x16() || self.has_existing_vertical_video();
        ok_16x9 && ok_9x16
    }

    /// Returns the preferred local MP4 path for TikTok upload (prefers 9:16 vertical, falls back to 16:9).
    pub fn best_tiktok_video_path(&self) -> Option<&str> {
        if self.has_existing_vertical_video() {
            self.vertical_video_path
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
        } else if self.has_existing_video() {
            self.video_path
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
        } else {
            None
        }
    }

    /// Returns `true` iff `thumbnail_path` points to an existing non-empty file on disk.
    pub fn has_existing_thumbnail(&self) -> bool {
        let Some(raw) = self.thumbnail_path.as_deref() else {
            return false;
        };
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return false;
        }
        let path = std::path::Path::new(trimmed);
        path.is_file() && std::fs::metadata(path).map(|m| m.len() > 0).unwrap_or(false)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct YouTubePlaylistInfo {
    pub id: String,
    pub title: String,
    pub item_count: u64,
    pub privacy_status: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SeriesPlan {
    pub id: String,
    pub name: String,
    pub request: PlanRequest,
    pub created_at: String,
    pub episodes: Vec<Episode>,
    pub is_active: bool,
    #[serde(default)]
    pub youtube_playlist_id: Option<String>,
}

impl Default for SeriesPlan {
    fn default() -> Self {
        Self {
            id: Uuid::new_v4().to_string(),
            name: String::new(),
            request: PlanRequest::default(),
            created_at: Local::now().to_rfc3339(),
            episodes: Vec::new(),
            is_active: true,
            youtube_playlist_id: None,
        }
    }
}

impl SeriesPlan {
    pub fn stats(&self) -> DashboardStats {
        DashboardStats::from_plan(self)
    }

    pub fn published_count(&self) -> usize {
        self.episodes
            .iter()
            .filter(|e| e.status == EpisodeStatus::Published)
            .count()
    }

    pub fn failed_count(&self) -> usize {
        self.episodes
            .iter()
            .filter(|e| e.status == EpisodeStatus::Failed)
            .count()
    }

    pub fn in_progress_count(&self) -> usize {
        self.episodes
            .iter()
            .filter(|e| e.status.is_in_progress())
            .count()
    }

    pub fn planned_count(&self) -> usize {
        self.episodes
            .iter()
            .filter(|e| e.status == EpisodeStatus::Planned)
            .count()
    }

    pub fn completion_pct(&self) -> f32 {
        if self.episodes.is_empty() {
            return 0.0;
        }
        (self.published_count() as f32 / self.episodes.len() as f32) * 100.0
    }

    /// Recomputes the scheduled timeline for all episodes starting from episode #01
    /// (`offset 0` = `new_date`, `offset 1` = `new_date + 1 day`, etc., ordered by `index` ascending).
    /// When `new_time` is `Some(t)` and valid `HH:MM`, updates `scheduled_time` on `#01` and
    /// every non-`Published` episode so the series schedule stays consistent.
    /// Returns the number of episodes updated, or `0` if `new_date` is invalid or there are no episodes.
    pub fn cascade_timeline_from_first_episode(
        &mut self,
        new_date: &str,
        new_time: Option<&str>,
    ) -> usize {
        let Ok(base_date) = NaiveDate::parse_from_str(new_date.trim(), "%Y-%m-%d") else {
            return 0;
        };
        if self.episodes.is_empty() {
            return 0;
        }

        let normalized_time = new_time.and_then(normalize_hh_mm);

        let mut order: Vec<usize> = (0..self.episodes.len()).collect();
        order.sort_by_key(|&i| self.episodes[i].index);

        for (offset, &vec_idx) in order.iter().enumerate() {
            let ep = &mut self.episodes[vec_idx];
            ep.scheduled_date = (base_date + Duration::days(offset as i64))
                .format("%Y-%m-%d")
                .to_string();
            if let Some(ref time_str) = normalized_time {
                if offset == 0 || ep.status != EpisodeStatus::Published {
                    ep.scheduled_time = time_str.clone();
                }
            }
        }

        order.len()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum AutomationState {
    #[default]
    Idle,
    GeneratingPlan,
    Running,
    Paused,
    Completed,
    Error(String),
}

impl AutomationState {
    pub fn is_busy(&self) -> bool {
        matches!(
            self,
            AutomationState::GeneratingPlan | AutomationState::Running
        )
    }

    pub fn label(&self) -> &str {
        match self {
            AutomationState::Idle => "Idle",
            AutomationState::GeneratingPlan => "Generating Plan",
            AutomationState::Running => "Running",
            AutomationState::Paused => "Paused",
            AutomationState::Completed => "Completed",
            AutomationState::Error(_) => "Error",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PipelineProgress {
    pub current_episode_index: Option<usize>,
    pub current_step: String,
    pub step_progress: f32,
    pub state: AutomationState,
}

impl Default for PipelineProgress {
    fn default() -> Self {
        Self {
            current_episode_index: None,
            current_step: "Ready".to_string(),
            step_progress: 0.0,
            state: AutomationState::Idle,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct DashboardStats {
    pub total_plans: usize,
    pub total_episodes: usize,
    pub published_count: usize,
    pub video_ready_count: usize,
    pub failed_count: usize,
    pub in_progress_count: usize,
    pub planned_count: usize,
    pub completion_pct: f32,
    /// Chronologically sorted (YYYY-MM-DD, published_count) pairs for chart rendering.
    pub daily_uploads: Vec<(String, usize)>,
}

impl DashboardStats {
    pub fn from_plan(plan: &SeriesPlan) -> Self {
        Self::from_plans(std::slice::from_ref(plan))
    }

    pub fn from_plans(plans: &[SeriesPlan]) -> Self {
        let mut total_episodes = 0usize;
        let mut published_count = 0usize;
        let mut video_ready_count = 0usize;
        let mut failed_count = 0usize;
        let mut in_progress_count = 0usize;
        let mut planned_count = 0usize;
        let mut daily_map: BTreeMap<String, usize> = BTreeMap::new();

        for plan in plans {
            for ep in &plan.episodes {
                total_episodes += 1;
                match ep.status {
                    EpisodeStatus::Published => {
                        published_count += 1;
                        let day = ep
                            .published_at
                            .as_deref()
                            .and_then(|ts| ts.get(..10))
                            .filter(|d| !d.is_empty())
                            .unwrap_or(&ep.scheduled_date);
                        if !day.is_empty() {
                            *daily_map.entry(day.to_string()).or_insert(0) += 1;
                        }
                    }
                    EpisodeStatus::VideoReady => video_ready_count += 1,
                    EpisodeStatus::Failed => failed_count += 1,
                    EpisodeStatus::Planned => planned_count += 1,
                    _ if ep.status.is_in_progress() => in_progress_count += 1,
                    _ => {}
                }
            }
        }

        let completion_pct = if total_episodes == 0 {
            0.0
        } else {
            (published_count as f32 / total_episodes as f32) * 100.0
        };

        Self {
            total_plans: plans.len(),
            total_episodes,
            published_count,
            video_ready_count,
            failed_count,
            in_progress_count,
            planned_count,
            completion_pct,
            daily_uploads: daily_map.into_iter().collect(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LogLevel {
    Info,
    Step,
    Success,
    Warning,
    Error,
}

impl LogLevel {
    pub fn label(&self) -> &'static str {
        match self {
            LogLevel::Info => "INFO",
            LogLevel::Step => "STEP",
            LogLevel::Success => "OK",
            LogLevel::Warning => "WARN",
            LogLevel::Error => "ERROR",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogEntry {
    pub timestamp: String,
    pub level: LogLevel,
    pub stage: String,
    pub message: String,
}

impl LogEntry {
    pub fn new(level: LogLevel, stage: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            timestamp: Local::now().format("%H:%M:%S").to_string(),
            level,
            stage: stage.into(),
            message: message.into(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum SkillScope {
    #[default]
    Both,
    Planning,
    Scripting,
}

impl SkillScope {
    pub fn label(&self) -> &'static str {
        match self {
            SkillScope::Both => "Tất cả (Kế hoạch & Video)",
            SkillScope::Planning => "Chỉ lập kế hoạch",
            SkillScope::Scripting => "Chỉ kịch bản & Video",
        }
    }

    pub fn short_label(&self) -> &'static str {
        match self {
            SkillScope::Both => "Tất cả",
            SkillScope::Planning => "Kế hoạch",
            SkillScope::Scripting => "Kịch bản & Video",
        }
    }

    pub fn all() -> &'static [SkillScope] {
        &[SkillScope::Both, SkillScope::Planning, SkillScope::Scripting]
    }

    pub fn applies_to_planning(&self) -> bool {
        matches!(self, SkillScope::Both | SkillScope::Planning)
    }

    pub fn applies_to_scripting(&self) -> bool {
        matches!(self, SkillScope::Both | SkillScope::Scripting)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SkillAspectRatio {
    #[default]
    All,
    Landscape16x9,
    Portrait9x16,
}

impl SkillAspectRatio {
    pub fn as_db_str(&self) -> &'static str {
        match self {
            SkillAspectRatio::All => "all",
            SkillAspectRatio::Landscape16x9 => "16x9",
            SkillAspectRatio::Portrait9x16 => "9x16",
        }
    }

    pub fn from_db_str(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "16x9" | "16:9" | "landscape16x9" => SkillAspectRatio::Landscape16x9,
            "9x16" | "9:16" | "portrait9x16" => SkillAspectRatio::Portrait9x16,
            _ => SkillAspectRatio::All,
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            SkillAspectRatio::All => "Tất cả (16:9 & 9:16)",
            SkillAspectRatio::Landscape16x9 => "Chỉ 16:9 (Ngang)",
            SkillAspectRatio::Portrait9x16 => "Chỉ 9:16 (Dọc TikTok/Shorts)",
        }
    }

    pub fn short_label(&self) -> &'static str {
        match self {
            SkillAspectRatio::All => "16:9 & 9:16",
            SkillAspectRatio::Landscape16x9 => "16:9",
            SkillAspectRatio::Portrait9x16 => "9:16",
        }
    }

    pub fn all() -> &'static [SkillAspectRatio] {
        &[
            SkillAspectRatio::All,
            SkillAspectRatio::Landscape16x9,
            SkillAspectRatio::Portrait9x16,
        ]
    }

    pub fn applies_to_16x9(&self) -> bool {
        matches!(self, SkillAspectRatio::All | SkillAspectRatio::Landscape16x9)
    }

    pub fn applies_to_9x16(&self) -> bool {
        matches!(self, SkillAspectRatio::All | SkillAspectRatio::Portrait9x16)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SkillStyle {
    #[default]
    General,
    DarkWhiteboard,
    EditorialPaper,
    MinimalistKinetic,
    DocumentaryTimeline,
    InfographicExplainer,
    Custom,
}

impl SkillStyle {
    pub fn as_db_str(&self) -> &'static str {
        match self {
            SkillStyle::General => "general",
            SkillStyle::DarkWhiteboard => "dark_whiteboard",
            SkillStyle::EditorialPaper => "editorial_paper",
            SkillStyle::MinimalistKinetic => "minimalist_kinetic",
            SkillStyle::DocumentaryTimeline => "documentary_timeline",
            SkillStyle::InfographicExplainer => "infographic_explainer",
            SkillStyle::Custom => "custom",
        }
    }

    pub fn from_db_str(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "dark_whiteboard" => SkillStyle::DarkWhiteboard,
            "editorial_paper" => SkillStyle::EditorialPaper,
            "minimalist_kinetic" => SkillStyle::MinimalistKinetic,
            "documentary_timeline" => SkillStyle::DocumentaryTimeline,
            "infographic_explainer" => SkillStyle::InfographicExplainer,
            "custom" => SkillStyle::Custom,
            _ => SkillStyle::General,
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            SkillStyle::General => "Chung (Kịch bản / TTS / SEO)",
            SkillStyle::DarkWhiteboard => "Dark Engineering Whiteboard",
            SkillStyle::EditorialPaper => "Editorial / Vox Paper",
            SkillStyle::MinimalistKinetic => "Minimalist Kinetic",
            SkillStyle::DocumentaryTimeline => "Documentary Timeline",
            SkillStyle::InfographicExplainer => "Infographic Explainer",
            SkillStyle::Custom => "Custom Style",
        }
    }

    pub fn short_label(&self) -> &'static str {
        match self {
            SkillStyle::General => "Chung",
            SkillStyle::DarkWhiteboard => "Dark Whiteboard",
            SkillStyle::EditorialPaper => "Editorial Paper",
            SkillStyle::MinimalistKinetic => "Minimalist",
            SkillStyle::DocumentaryTimeline => "Documentary",
            SkillStyle::InfographicExplainer => "Infographic",
            SkillStyle::Custom => "Custom",
        }
    }

    pub fn all() -> &'static [SkillStyle] {
        &[
            SkillStyle::General,
            SkillStyle::DarkWhiteboard,
            SkillStyle::EditorialPaper,
            SkillStyle::MinimalistKinetic,
            SkillStyle::DocumentaryTimeline,
            SkillStyle::InfographicExplainer,
            SkillStyle::Custom,
        ]
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AiSkill {
    pub id: String,
    pub name: String,
    pub description: String,
    pub content: String,
    pub source_url: Option<String>,
    pub scope: SkillScope,
    #[serde(default)]
    pub aspect_ratio: SkillAspectRatio,
    #[serde(default)]
    pub style: SkillStyle,
    pub enabled: bool,
    pub updated_at: String,
}

impl Default for AiSkill {
    fn default() -> Self {
        Self {
            id: Uuid::new_v4().to_string(),
            name: String::new(),
            description: String::new(),
            content: String::new(),
            source_url: None,
            scope: SkillScope::Both,
            aspect_ratio: SkillAspectRatio::All,
            style: SkillStyle::General,
            enabled: true,
            updated_at: Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
        }
    }
}

/// Creator metadata returned by TikTok `/v2/post/publish/creator_info/query/`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct TikTokCreatorInfo {
    pub creator_username: String,
    pub creator_nickname: String,
    pub creator_avatar_url: String,
    pub privacy_level_options: Vec<String>,
    pub comment_disabled: bool,
    pub duet_disabled: bool,
    pub stitch_disabled: bool,
    pub max_video_post_duration_sec: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TikTokPublishMode {
    #[default]
    DirectPost,
    InboxDraft,
}

impl TikTokPublishMode {
    pub fn label(&self) -> &'static str {
        match self {
            TikTokPublishMode::DirectPost => "Đăng trực tiếp (Direct Post — video.publish)",
            TikTokPublishMode::InboxDraft => "Gửi bản nháp Inbox (Draft — video.upload)",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TikTokPublishRequest {
    pub plan_id: String,
    pub episode_id: String,
    pub video_path: String,
    pub caption: String,
    pub privacy_level: Option<String>,
    pub allow_comment: bool,
    pub allow_duet: bool,
    pub allow_stitch: bool,
    pub mode: TikTokPublishMode,
    pub music_usage_confirmed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TikTokPublishResult {
    pub plan_id: String,
    pub episode_id: String,
    pub publish_id: String,
    pub mode: TikTokPublishMode,
    pub status_message: String,
}

/// Distinguishes whether a paused session should resume the full Automation loop
/// or a single-episode run. (Single-video preview `GenerateVideoOnly` stops cleanly
/// without creating a resumable session, while still preserving its per-slide TTS cache.)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PausedSessionKind {
    Automation,
    SingleEpisode,
}

/// Checkpoint persisted to SQLite (`app_meta`) when Automation or RunSingleEpisode is paused.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PausedSession {
    pub plan_id: String,
    pub episode_id: String,
    pub episode_index: usize,
    pub kind: PausedSessionKind,
    pub stage_label: String,
    pub dry_run: bool,
    pub paused_at: String,
}

/// Identifies an in-flight asynchronous action triggered by a UI button so the UI can
/// immediately disable the button and display an animated loading spinner until completion.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum PendingAction {
    TestGemini,
    TestCitVoice,
    ToggleCitSidecar,
    TestRedis,
    YoutubeOAuth,
    FetchYouTubePlaylists,
    TikTokOAuth,
    ImportSkill,
    GeneratePlan,
    StartAutomation,
    ResumePaused,
    GenerateEpisodeVideo(String),
    RunSingleEpisode(String),
    RegenerateOutline(String),
    RegenerateNarration(String),
}

/// Runtime status of the embedded headless CIT Voice Studio sidecar.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum CitSidecarStatus {
    #[default]
    Stopped,
    Starting,
    Running {
        port: u16,
        managed: bool,
    },
    Unavailable(String),
}

/// Commands sent from UI thread -> background Tokio automation engine.
#[derive(Debug, Clone)]
pub enum EngineCommand {
    GeneratePlan(PlanRequest),
    StartAutomation {
        plan_id: String,
        dry_run: bool,
    },
    PauseAutomation,
    ResumePaused,
    ClearPaused,
    GenerateEpisodeVideo {
        plan_id: String,
        episode_id: String,
        dry_run: bool,
        force_regenerate: bool,
    },
    RegenerateEpisodeOutline {
        plan_id: String,
        episode_id: String,
        dry_run: bool,
    },
    RegenerateEpisodeNarration {
        plan_id: String,
        episode_id: String,
        dry_run: bool,
    },
    RunSingleEpisode {
        plan_id: String,
        episode_id: String,
        dry_run: bool,
    },
    TestGeminiConnection,
    FetchGeminiModels {
        api_key: String,
    },
    TestCitVoiceConnection {
        base_url: String,
    },
    StartCitSidecar {
        base_url: String,
    },
    StopCitSidecar,
    TestRedisConnection {
        url: String,
        password: String,
    },
    NotifyScheduleChanged,
    StartYoutubeOAuth,
    FetchYouTubePlaylists,
    StartTikTokOAuth,
    QueryTikTokCreatorInfo,
    PublishEpisodeToTikTok(TikTokPublishRequest),
    UpdateSettings(AppSettings),
    ImportSkillFromUrl {
        url: String,
    },
}

/// Events sent from background Tokio automation engine -> UI thread.
#[derive(Debug, Clone)]
pub enum EngineEvent {
    Log(LogEntry),
    PlanGenerated(SeriesPlan),
    PlanUpdated(SeriesPlan),
    ProgressUpdated(PipelineProgress),
    SettingsUpdated(AppSettings),
    GeminiModelsUpdated(GeminiModelCache),
    CitVoicesUpdated {
        voices: Vec<CitVoiceInfo>,
        engine_summary: String,
    },
    CitSidecarStatusChanged(CitSidecarStatus),
    YouTubePlaylistsUpdated(Vec<YouTubePlaylistInfo>),
    PausedSessionUpdated(Option<PausedSession>),
    ActionFinished(PendingAction),
    SkillsUpdated(Vec<AiSkill>),
    TikTokCreatorInfoLoaded(Result<TikTokCreatorInfo, String>),
    TikTokPublishFinished(Result<TikTokPublishResult, String>),
    Notification {
        is_error: bool,
        message: String,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_hh_mm_handles_valid_padded_and_invalid_values() {
        assert_eq!(normalize_hh_mm("19:00").as_deref(), Some("19:00"));
        assert_eq!(normalize_hh_mm("00:00").as_deref(), Some("00:00"));
        assert_eq!(normalize_hh_mm("23:59").as_deref(), Some("23:59"));
        assert_eq!(normalize_hh_mm("9:5").as_deref(), Some("09:05"));
        assert_eq!(normalize_hh_mm("  7:30 ").as_deref(), Some("07:30"));
        assert_eq!(normalize_hh_mm("24:00"), None);
        assert_eq!(normalize_hh_mm("12:60"), None);
        assert_eq!(normalize_hh_mm("-1:00"), None);
        assert_eq!(normalize_hh_mm("19:00:00"), None);
        assert_eq!(normalize_hh_mm("abc"), None);
        assert_eq!(normalize_hh_mm(""), None);
    }

    #[test]
    fn episode_scheduled_display_formats_date_and_time() {
        let ep = Episode {
            scheduled_date: "2026-12-07".to_string(),
            scheduled_time: "9:5".to_string(),
            ..Episode::default()
        };
        assert_eq!(ep.scheduled_display(), "2026-12-07 09:05");

        let ep_fallback = Episode {
            scheduled_date: "2026-12-07".to_string(),
            scheduled_time: "invalid".to_string(),
            ..Episode::default()
        };
        assert_eq!(ep_fallback.scheduled_display(), "2026-12-07 19:00");
    }

    #[test]
    fn episode_has_existing_video_validates_path_and_non_empty_file() {
        let temp_dir = std::env::temp_dir().join(format!("ays-video-check-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&temp_dir).unwrap();

        // Missing path -> false
        let ep_none = Episode {
            video_path: None,
            ..Episode::default()
        };
        assert!(!ep_none.has_existing_video());

        // Blank path -> false
        let ep_blank = Episode {
            video_path: Some("   ".to_string()),
            ..Episode::default()
        };
        assert!(!ep_blank.has_existing_video());

        // Nonexistent path -> false
        let missing_path = temp_dir.join("missing.mp4");
        let ep_missing = Episode {
            video_path: Some(missing_path.to_string_lossy().to_string()),
            ..Episode::default()
        };
        assert!(!ep_missing.has_existing_video());

        // Empty 0-byte file -> false
        let empty_path = temp_dir.join("empty.mp4");
        std::fs::write(&empty_path, b"").unwrap();
        let ep_empty = Episode {
            video_path: Some(empty_path.to_string_lossy().to_string()),
            ..Episode::default()
        };
        assert!(!ep_empty.has_existing_video());

        // Non-empty file -> true
        let valid_path = temp_dir.join("valid.mp4");
        std::fs::write(&valid_path, b"fake-mp4-bytes").unwrap();
        let ep_valid = Episode {
            video_path: Some(valid_path.to_string_lossy().to_string()),
            ..Episode::default()
        };
        assert!(ep_valid.has_existing_video());

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn episode_has_content_outline_checks_non_empty_content_outline() {
        let ep_empty = Episode {
            content_outline: String::new(),
            ..Episode::default()
        };
        assert!(!ep_empty.has_content_outline());

        let ep_whitespace = Episode {
            content_outline: "   \n\t  ".to_string(),
            ..Episode::default()
        };
        assert!(!ep_whitespace.has_content_outline());

        let ep_ready = Episode {
            content_outline: "- Hook: Giới thiệu Rust\n- Section 1: Ownership".to_string(),
            ..Episode::default()
        };
        assert!(ep_ready.has_content_outline());
    }

    #[test]
    fn episode_has_generated_content_checks_non_empty_narration_script() {
        let ep_empty = Episode {
            narration_script: String::new(),
            ..Episode::default()
        };
        assert!(!ep_empty.has_generated_content());

        let ep_whitespace = Episode {
            narration_script: "   \n\t  ".to_string(),
            ..Episode::default()
        };
        assert!(!ep_whitespace.has_generated_content());

        let ep_ready = Episode {
            narration_script: "Xin chào các bạn đến với tập 1.".to_string(),
            ..Episode::default()
        };
        assert!(ep_ready.has_generated_content());
    }

    #[test]
    fn app_settings_has_gemini_configured_handles_api_key_and_cli() {
        let mut settings = AppSettings::default();
        assert_eq!(settings.gemini_backend, GeminiBackend::Cli);
        assert_eq!(settings.gemini_cli_path, "agy");
        assert!(settings.cli_enable_video_pass);
        assert!(!settings.cli_system_prompt_metadata.trim().is_empty());
        assert!(!settings.cli_system_prompt_video.trim().is_empty());
        assert!(settings.has_gemini_configured());

        // App uses agy CLI exclusively: clearing API key keeps it configured,
        // while blanking gemini_cli_path marks it unconfigured.
        settings.gemini_api_key.clear();
        assert!(settings.has_gemini_configured());

        settings.gemini_cli_path = "   ".to_string();
        assert!(!settings.has_gemini_configured());

        settings.gemini_cli_path = r"C:\Users\Dev\bin\agy.cmd".to_string();
        assert!(settings.has_gemini_configured());
    }

    #[test]
    fn default_cli_system_prompt_video_enforces_phrase_synced_motion_and_clean_canvas() {
        assert!(DEFAULT_CLI_SYSTEM_PROMPT_VIDEO.contains("slide_timings[i]"));
        assert!(DEFAULT_CLI_SYSTEM_PROMPT_VIDEO.contains("subtitles[].startSecs"));
        assert!(DEFAULT_CLI_SYSTEM_PROMPT_VIDEO.contains("strokeDashoffset"));
        assert!(DEFAULT_CLI_SYSTEM_PROMPT_VIDEO.contains("2–3 giây"));
        assert!(DEFAULT_CLI_SYSTEM_PROMPT_VIDEO.contains("TUYỆT ĐỐI KHÔNG render thanh phụ đề"));
        assert!(DEFAULT_CLI_SYSTEM_PROMPT_VIDEO.contains("GeneratedEpisode.tsx"));
    }

    #[test]
    fn plan_request_start_date_defaults_to_empty_and_deserializes_backward_compat() {
        let req = PlanRequest::default();
        assert_eq!(req.start_date, "");

        let legacy_json = r#"{"topic":"Rust","min_episodes":5}"#;
        let parsed: PlanRequest = serde_json::from_str(legacy_json).unwrap();
        assert_eq!(parsed.topic, "Rust");
        assert_eq!(parsed.start_date, "");
    }

    #[test]
    fn cascade_timeline_from_first_episode_shifts_dates_by_plus_one_day_and_updates_time() {
        let mut plan = SeriesPlan {
            episodes: vec![
                Episode {
                    index: 3,
                    scheduled_date: "2026-01-01".to_string(),
                    scheduled_time: "18:00".to_string(),
                    status: EpisodeStatus::Published,
                    ..Episode::default()
                },
                Episode {
                    index: 1,
                    scheduled_date: "2026-01-01".to_string(),
                    scheduled_time: "19:00".to_string(),
                    status: EpisodeStatus::Planned,
                    ..Episode::default()
                },
                Episode {
                    index: 2,
                    scheduled_date: "2026-01-01".to_string(),
                    scheduled_time: "19:00".to_string(),
                    status: EpisodeStatus::VideoReady,
                    ..Episode::default()
                },
            ],
            ..SeriesPlan::default()
        };

        let updated = plan.cascade_timeline_from_first_episode("2026-12-30", Some("9:5"));
        assert_eq!(updated, 3);

        let ep1 = plan.episodes.iter().find(|e| e.index == 1).unwrap();
        let ep2 = plan.episodes.iter().find(|e| e.index == 2).unwrap();
        let ep3 = plan.episodes.iter().find(|e| e.index == 3).unwrap();

        assert_eq!(ep1.scheduled_date, "2026-12-30");
        assert_eq!(ep1.scheduled_time, "09:05");
        assert_eq!(ep2.scheduled_date, "2026-12-31");
        assert_eq!(ep2.scheduled_time, "09:05");
        // Year rollover + Published episode keeps its original scheduled_time
        assert_eq!(ep3.scheduled_date, "2027-01-01");
        assert_eq!(ep3.scheduled_time, "18:00");
    }

    #[test]
    fn cascade_timeline_from_first_episode_rejects_invalid_date_and_preserves_time_when_none() {
        let mut plan = SeriesPlan {
            episodes: vec![
                Episode {
                    index: 1,
                    scheduled_date: "2026-05-01".to_string(),
                    scheduled_time: "20:00".to_string(),
                    ..Episode::default()
                },
                Episode {
                    index: 2,
                    scheduled_date: "2026-05-02".to_string(),
                    scheduled_time: "21:30".to_string(),
                    ..Episode::default()
                },
            ],
            ..SeriesPlan::default()
        };

        assert_eq!(plan.cascade_timeline_from_first_episode("not-a-date", Some("10:00")), 0);
        assert_eq!(plan.episodes[0].scheduled_date, "2026-05-01");
        assert_eq!(plan.episodes[0].scheduled_time, "20:00");

        let updated = plan.cascade_timeline_from_first_episode("2026-06-10", None);
        assert_eq!(updated, 2);
        assert_eq!(plan.episodes[0].scheduled_date, "2026-06-10");
        assert_eq!(plan.episodes[0].scheduled_time, "20:00");
        assert_eq!(plan.episodes[1].scheduled_date, "2026-06-11");
        assert_eq!(plan.episodes[1].scheduled_time, "21:30");
    }
}
