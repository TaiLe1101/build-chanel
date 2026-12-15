use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{anyhow, Context, Result};
use chrono::Local;
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::Value;
use uuid::Uuid;

use crate::models::{
    default_cli_system_prompt_metadata, default_cli_system_prompt_video, AiSkill, AppSettings,
    Episode, EpisodeStatus, EpisodeVideoFormat, GeminiBackend, GeminiModelCache, GeminiModelInfo,
    PausedSession, PlanRequest, SeriesPlan, SkillAspectRatio, SkillScope, SkillStyle, SlideSpec,
    TtsEngine, VideoPrivacy, DEFAULT_GEMINI_CLI_PATH,
};

pub const DEFAULT_DATA_DIR: &str = "data";
pub const DB_FILE: &str = "auto_youtube.db";
pub const SETTINGS_FILE: &str = "settings.json";
pub const PLANS_FILE: &str = "plans.json";
pub const GEMINI_MODELS_FILE: &str = "gemini_models.json";
pub const SKILLS_FILE: &str = "skills.json";

const META_GEMINI_MODELS_FETCHED_AT: &str = "gemini_models_fetched_at";
const META_MIGRATED_SETTINGS: &str = "legacy_migrated_settings";
const META_MIGRATED_PLANS: &str = "legacy_migrated_plans";
const META_MIGRATED_GEMINI_MODELS: &str = "legacy_migrated_gemini_models";
const META_MIGRATED_SKILLS: &str = "legacy_migrated_skills";
const META_SEEDED_DEFAULT_REMOTION_SKILL: &str = "seeded_default_remotion_skill";
const META_SEEDED_DEFAULT_REMOTION_SKILL_V2: &str = "seeded_default_remotion_skill_v2";
const META_SEEDED_DEFAULT_REMOTION_SKILL_V3: &str = "seeded_default_remotion_skill_v3";
const META_SEEDED_DEFAULT_REMOTION_SKILL_V4: &str = "seeded_default_remotion_skill_v4";
const META_SEEDED_DEFAULT_VERTICAL_SKILL_V1: &str = "seeded_default_vertical_skill_v1";
const META_MIGRATED_CLI_PATH_TO_AGY: &str = "migrated_cli_path_to_agy";

pub const DEFAULT_REMOTION_SKILL_ID: &str = "default-remotion-cuongit-16x9";
pub const DEFAULT_VERTICAL_REMOTION_SKILL_ID: &str = "default-remotion-vertical-9x16";
pub const DEFAULT_REMOTION_SKILL_URL: &str =
    "https://github.com/Cuongyd196/remotion-cuongit-template";

const DEFAULT_VERTICAL_REMOTION_SKILL_DESCRIPTION: &str = "Skill mặc định tạo video dọc 9:16 (1080x1920 @ 30fps) cho TikTok & YouTube Shorts phong cách Dark Engineering Whiteboard: micro-scene 3–6 giây, bố cục dọc căn giữa an toàn tránh UI TikTok, hiệu ứng kinetic theo từng câu chữ.";

const DEFAULT_VERTICAL_REMOTION_SKILL_CONTENT: &str = r#"# Remotion 9:16 Vertical Studio (TikTok & YouTube Shorts — 1080x1920 @ 30fps)

Skill chuyên dụng cho video dọc **9:16 (`1080x1920 @ 30fps`)** xuất bằng `GeneratedEpisodeVertical` cho **TikTok & YouTube Shorts**, kế thừa phong cách **Dark Engineering Whiteboard** nhưng tối ưu toàn bộ bố cục cho màn hình điện thoại:

## 1. Vùng An Toàn Màn Hình Dọc (TikTok / Shorts Safe Zone)
- **Top Safe Margin:** giữ trống tối thiểu `180px` phía trên (tránh thanh tab Following/For You & tai thỏ).
- **Bottom Safe Margin:** giữ trống tối thiểu `340px` phía dưới (tránh caption & thanh nhạc TikTok).
- **Right Safe Margin:** giữ trống tối thiểu `140px` mép phải (tránh cụm nút Tim / Comment / Share).
- Đặt toàn bộ sơ đồ, thẻ điểm nhấn, số liệu lớn, block code căn giữa trong vùng an toàn trung tâm (`x: 64..920`, `y: 200..1540`).

## 2. Nhịp Độ Kinetic Nhanh Cho Video Ngắn (`3–6 giây/micro-scene`)
- Mỗi micro-scene bám 1:1 vào `slide_timings[i]` và kích hoạt chuyển động ở đúng từng frame `subtitles[].startSecs`.
- Sắp xếp sơ đồ theo **trục dọc (Top -> Bottom)** thay vì dàn ngang: node trên chảy xuống node dưới qua đường nối SVG vẽ dần (`strokeDashoffset`).
- Chữ to, rõ trên điện thoại: tiêu đề `44–56px`, số liệu nổi bật `84–120px`, nhãn node `26–32px`, `code_snippet` tối đa 5–7 dòng chữ to dễ đọc.
- Giữ **Clean Canvas** (không vẽ thanh phụ đề dưới đáy, không header/watermark, chỉ 1 thanh tiến trình `3px` ở mép trên hoặc dưới cùng) và `SfxTrack` tinh tế `-18dB` đến `-22dB`.
"#;

const DEFAULT_REMOTION_SKILL_DESCRIPTION: &str = "Skill mặc định tạo kịch bản & motion-graphics 16:9 (1920x1080 @ 30fps) phong cách Dark Engineering Whiteboard — Sentence-Synced Kinetic Micro-Scenes (3–7 giây/scene, 1–2 câu nói/slide), clean canvas không phụ đề/header, chuyển động bám sát từng câu chữ.";

const DEFAULT_REMOTION_SKILL_CONTENT: &str = r#"# Remotion 16:9 Tech-Explainer Video Studio (Sentence-Synced Kinetic Visual Storytelling — 1920x1080 @ 30fps)

Skill mặc định tối ưu kịch bản tech-essay tiếng Việt và đồ họa chuyển động (motion graphics) cho video YouTube ngang **16:9 (`1920x1080 @ 30fps`)** dựng tự động bằng `remotion-template/` (`AutoEpisodeVideo`), theo phong cách **Dark Engineering Whiteboard — Sentence-Synced Kinetic Visual Storytelling**: **cắt cảnh nhanh 3–7 giây/micro-scene**, ít chữ — nhiều hình, clean canvas tuyệt đối, chuyển động Remotion bám sát từng câu chữ giọng đọc.

## 1. Mạch Kể chuyện Tech-Essay Tự nhiên & Linh hoạt
Giọng điệu **điềm tĩnh, sắc sảo, giàu ẩn dụ đời thường**, dẫn dắt người xem tự nhiên theo 5 giai đoạn linh hoạt (không gò bó cứng nhắc vào các nhịp dài lê thê):
1. **Hook:** Mở trực diện bằng một hiện tượng thực tế hoặc câu hỏi nghịch lý gây tò mò ngay trong 5–10 giây đầu.
2. **Vấn đề:** Chỉ ra điểm nghẽn, xung đột hoặc bài toán đánh đổi (`VS`) ở quy mô thực tế.
3. **Cơ chế lõi:** Giải thích nguyên lý/mô hình tư duy cốt lõi bằng sơ đồ kiến trúc, luồng dữ liệu hoặc ẩn dụ trực quan.
4. **Minh họa trực quan:** Chứng minh bằng số liệu định lượng (`70%`, `10x`, `0ms`), trường hợp thực tế hoặc đoạn `code_snippet` / terminal ngắn gọn tô sáng đúng dòng mấu chốt.
5. **Đánh đổi & Đúc kết:** Nhìn thẳng vào giới hạn thực tế và chốt lại 1–2 tư duy cốt lõi đắt giá cho người xem.

## 2. Nhịp độ Sentence-Synced Micro-Scene (`3–7 giây/scene`, ~10–14 micro-scenes/phút)
- **Tốc độ chuyển cảnh nhanh & liên tục (`3–7 giây/scene`, ~10–14 micro-scenes/phút):** mỗi micro-scene tương ứng đúng **1–2 câu nói ngắn (`15–35 từ`)** gắn trực tiếp trong `slides[i].narration` để hình ảnh đổi nhịp liên tục theo lời đọc:
  - **Video 3–5 phút:** chia thành **30–55 micro-scenes** (tuyệt đối không còn 10–15 slide tĩnh kéo dài 15–25 giây).
  - **Video 10–15 phút:** chia thành **80–140 micro-scenes**.
- **Ít chữ, nhiều hình (Visual-First):**
  - **`heading`:** thật ngắn gọn, sắc nét (≤ 48 ký tự), không đánh số thừa kiểu `Slide 1:`.
  - **`bullets`:** 2–4 nhãn trực quan cực gọn **≤ 6 từ/bullet**, đóng vai trò **nhãn sơ đồ / node / metric / từ khóa kinetic** (ví dụ: `Cache Miss`, `Write-Ahead Log`, `Latency -68%`, `Zero-Copy`), **không** viết đoạn văn dài lên màn hình.
  - **`code_snippet`:** chỉ dùng khi cần chứng minh kỹ thuật (4–8 dòng gọn gàng, tô sáng đúng dòng mấu chốt).
  - **`slides[i].narration`:** đúng **1–2 câu nói ngắn (`15–35 từ`)** tiếng Việt tự nhiên, khớp 1:1 với nội dung hiển thị ở micro-scene đó; Plain TTS tuyệt đối không chèn ký tự markdown (`**`, `#`, `` ` ``) hay chỉ dẫn sân khấu. Tổng độ dài lời thoại khớp `target_duration_mins` (~140–155 từ/phút).

## 3. Chuyển động Bám sát Từng Câu chữ (Phrase-Synced Choreography)
- Mọi thành phần Remotion (**node sơ đồ**, **mũi tên SVG vẽ dần `strokeDashoffset`**, **số liệu count-up**, **từ khóa kinetic typography**, **dòng code highlight**, **biểu đồ so sánh**, **camera pan/zoom**) PHẢI bật hoặc chuyển trạng thái **đúng frame** mà câu/từ khóa đó được đọc dựa theo `subtitles[].startSecs` và `slide_timings[]`.
- **Tuyệt đối không để màn hình đứng yên quá 2–3 giây:** luôn kết hợp spring entrance mượt, chuyển động camera pan/zoom tinh tế, luồng hạt dữ liệu trên đường nối và nhịp cắt cảnh dứt khoát khớp 1:1 với `slide_timings[i]`.

## 4. Quy tắc Clean Canvas (Khung hình Sạch Tuyệt đối)
- **KHÔNG render** thanh phụ đề (subtitle / captions) đè lên video — `subtitles[]` chỉ được dùng làm mốc thời gian kích hoạt hiệu ứng motion graphics.
- **KHÔNG render** thanh header, số tập/slide (`EP 01 · 05/06`), đồng hồ thời gian, watermark kênh hay thẻ kicker thừa.
- **Chỉ giữ duy nhất** thanh tiến trình mỏng **`2px`** sát mép dưới cùng — nhường 100% khung hình 16:9 cho sơ đồ kiến trúc, biểu đồ và chuyển động kể chuyện.

## 5. Hệ thống Visual Dark Engineering Whiteboard & Âm thanh (16:9)
- **Bảng màu chuẩn:** Nền matte obsidian `#111318` + lưới kiến trúc mờ `64px × 64px`; bề mặt card/node `#1B1F26` viền `#323946`; chữ trắng `#F8FAFC`, chữ phụ `#CBD5E1` / `#94A3B8`; điểm nhấn vàng ấm `#F5C04F`, cam đất `#D97757`, đỏ san hô `#F06464` (`VS`/error), xanh lá `#84CC7A` (xác nhận/kết quả), xanh lam `#7EB6C9` (đường nối/luồng dữ liệu).
- **Typography:** `Be Vietnam Pro` (tiếng Việt sắc nét) + `JetBrains Mono` (code, terminal, metric kỹ thuật).
- **Âm thanh (`SfxTrack`):** hiệu ứng tinh tế (`mallet`/`pop`/`tick`/`ding`/`chime`) ở mức **`-18dB` đến `-22dB`** để nhấn các nhịp chuyển cảnh và thời điểm xuất hiện điểm nhấn mà không lấn át giọng đọc.
"#;

const SCHEMA_SQL: &str = r#"
CREATE TABLE IF NOT EXISTS app_settings (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    gemini_backend TEXT NOT NULL DEFAULT 'ApiKey',
    gemini_cli_path TEXT NOT NULL DEFAULT 'agy',
    cli_system_prompt_metadata TEXT NOT NULL DEFAULT '',
    cli_enable_video_pass INTEGER NOT NULL DEFAULT 1,
    cli_system_prompt_video TEXT NOT NULL DEFAULT '',
    gemini_api_key TEXT NOT NULL,
    gemini_model TEXT NOT NULL,
    youtube_api_key TEXT NOT NULL,
    youtube_credentials_path TEXT NOT NULL,
    youtube_client_id TEXT NOT NULL,
    youtube_client_secret TEXT NOT NULL,
    youtube_refresh_token TEXT NOT NULL,
    youtube_access_token TEXT NOT NULL,
    youtube_channel_name TEXT NOT NULL,
    default_privacy TEXT NOT NULL,
    output_dir TEXT NOT NULL,
    ffmpeg_path TEXT NOT NULL,
    tts_engine TEXT NOT NULL DEFAULT 'cit_voice_studio',
    cit_voice_url TEXT NOT NULL DEFAULT 'http://127.0.0.1:8001',
    tts_speed REAL NOT NULL DEFAULT 1.0,
    tts_voice TEXT NOT NULL,
    dry_run INTEGER NOT NULL,
    redis_enabled INTEGER NOT NULL DEFAULT 1,
    redis_url TEXT NOT NULL DEFAULT 'redis://127.0.0.1:6379',
    redis_password TEXT NOT NULL DEFAULT '',
    minimize_to_tray INTEGER NOT NULL DEFAULT 1,
    tiktok_client_key TEXT NOT NULL DEFAULT '',
    tiktok_client_secret TEXT NOT NULL DEFAULT '',
    tiktok_access_token TEXT NOT NULL DEFAULT '',
    tiktok_refresh_token TEXT NOT NULL DEFAULT '',
    tiktok_open_id TEXT NOT NULL DEFAULT '',
    tiktok_display_name TEXT NOT NULL DEFAULT '',
    tiktok_avatar_url TEXT NOT NULL DEFAULT '',
    tiktok_auto_publish INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS series_plans (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    created_at TEXT NOT NULL,
    is_active INTEGER NOT NULL,
    topic TEXT NOT NULL,
    min_episodes INTEGER NOT NULL,
    min_duration_mins INTEGER NOT NULL,
    max_duration_mins INTEGER NOT NULL,
    episodes_per_day INTEGER NOT NULL,
    start_date TEXT NOT NULL DEFAULT '',
    default_publish_time TEXT NOT NULL DEFAULT '19:00',
    language TEXT NOT NULL,
    extra_instructions TEXT NOT NULL,
    youtube_playlist_id TEXT,
    sort_order INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS episodes (
    id TEXT PRIMARY KEY,
    plan_id TEXT NOT NULL REFERENCES series_plans(id) ON DELETE CASCADE,
    idx INTEGER NOT NULL,
    title TEXT NOT NULL,
    description TEXT NOT NULL,
    tags_json TEXT NOT NULL,
    content_outline TEXT NOT NULL,
    narration_script TEXT NOT NULL,
    slides_json TEXT NOT NULL DEFAULT '[]',
    target_duration_mins REAL NOT NULL,
    scheduled_date TEXT NOT NULL,
    scheduled_time TEXT NOT NULL DEFAULT '19:00',
    status TEXT NOT NULL,
    video_format TEXT NOT NULL DEFAULT '16x9',
    video_path TEXT,
    vertical_video_path TEXT,
    thumbnail_path TEXT,
    youtube_video_id TEXT,
    youtube_url TEXT,
    published_at TEXT,
    tiktok_publish_id TEXT,
    tiktok_published_at TEXT,
    error_message TEXT
);

CREATE INDEX IF NOT EXISTS idx_episodes_plan_id ON episodes(plan_id, idx);

CREATE TABLE IF NOT EXISTS gemini_models (
    id TEXT PRIMARY KEY,
    display_name TEXT NOT NULL,
    description TEXT NOT NULL,
    sort_order INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS app_meta (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS ai_skills (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    description TEXT NOT NULL,
    content TEXT NOT NULL,
    source_url TEXT,
    scope TEXT NOT NULL,
    aspect_ratio TEXT NOT NULL DEFAULT 'all',
    style TEXT NOT NULL DEFAULT 'general',
    enabled INTEGER NOT NULL,
    updated_at TEXT NOT NULL,
    sort_order INTEGER NOT NULL DEFAULT 0
);
"#;

fn privacy_to_db(privacy: VideoPrivacy) -> &'static str {
    privacy.as_str()
}

fn privacy_from_db(raw: &str) -> VideoPrivacy {
    match raw.trim().to_ascii_lowercase().as_str() {
        "unlisted" => VideoPrivacy::Unlisted,
        "public" => VideoPrivacy::Public,
        _ => VideoPrivacy::Private,
    }
}

fn gemini_backend_to_db(backend: GeminiBackend) -> &'static str {
    backend.as_str()
}

fn gemini_backend_from_db(_raw: &str) -> GeminiBackend {
    // Antigravity CLI (agy) is the sole supported Gemini backend.
    GeminiBackend::Cli
}

fn tts_engine_to_db(engine: TtsEngine) -> &'static str {
    engine.as_str()
}

fn tts_engine_from_db(_raw: &str) -> TtsEngine {
    // Legacy "windows_sapi" / "WindowsSapi" / "sapi" rows normalize smoothly to CIT Voice Studio.
    TtsEngine::CitVoiceStudio
}

fn episode_status_to_db(status: EpisodeStatus) -> &'static str {
    match status {
        EpisodeStatus::Planned => "Planned",
        EpisodeStatus::GeneratingScript => "GeneratingScript",
        EpisodeStatus::GeneratingAudio => "GeneratingAudio",
        EpisodeStatus::RenderingVideo => "RenderingVideo",
        EpisodeStatus::VideoReady => "VideoReady",
        EpisodeStatus::Uploading => "Uploading",
        EpisodeStatus::Published => "Published",
        EpisodeStatus::Failed => "Failed",
    }
}

fn episode_status_from_db(raw: &str) -> EpisodeStatus {
    match raw.trim() {
        "GeneratingScript" => EpisodeStatus::GeneratingScript,
        "GeneratingAudio" => EpisodeStatus::GeneratingAudio,
        "RenderingVideo" => EpisodeStatus::RenderingVideo,
        "VideoReady" => EpisodeStatus::VideoReady,
        "Uploading" => EpisodeStatus::Uploading,
        "Published" => EpisodeStatus::Published,
        "Failed" => EpisodeStatus::Failed,
        _ => EpisodeStatus::Planned,
    }
}

fn skill_scope_to_db(scope: SkillScope) -> &'static str {
    match scope {
        SkillScope::Both => "both",
        SkillScope::Planning => "planning",
        SkillScope::Scripting => "scripting",
    }
}

fn skill_scope_from_db(raw: &str) -> SkillScope {
    match raw.trim().to_ascii_lowercase().as_str() {
        "planning" => SkillScope::Planning,
        "scripting" => SkillScope::Scripting,
        _ => SkillScope::Both,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct YoutubeOAuthFileCredentials {
    pub client_id: String,
    pub client_secret: String,
    pub redirect_uris: Vec<String>,
}

/// Parses Google Cloud Console OAuth2 credential JSON in `installed`, `web`, or flat format.
pub fn parse_youtube_oauth_credentials_json(raw: &str) -> Result<YoutubeOAuthFileCredentials> {
    let root: Value = serde_json::from_str(raw)
        .context("Không thể parse JSON từ file YouTube OAuth credentials")?;

    let container = root
        .get("installed")
        .or_else(|| root.get("web"))
        .unwrap_or(&root);

    let client_id = container
        .get("client_id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| anyhow!("File OAuth JSON thiếu trường 'client_id' hợp lệ."))?
        .to_string();

    let client_secret = container
        .get("client_secret")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| anyhow!("File OAuth JSON thiếu trường 'client_secret' hợp lệ."))?
        .to_string();

    let redirect_uris = container
        .get("redirect_uris")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();

    Ok(YoutubeOAuthFileCredentials {
        client_id,
        client_secret,
        redirect_uris,
    })
}

/// Reads and parses a Google OAuth2 credentials JSON file (e.g. `data/credentials/yt-v3.json`).
pub fn load_youtube_oauth_credentials_file(path: &Path) -> Result<YoutubeOAuthFileCredentials> {
    if !path.exists() {
        return Err(anyhow!(
            "Không tìm thấy file OAuth JSON tại '{}'",
            path.display()
        ));
    }
    let raw = fs::read_to_string(path)
        .with_context(|| format!("Không thể đọc file OAuth JSON '{}'", path.display()))?;
    parse_youtube_oauth_credentials_json(&raw)
}

#[derive(Debug, Clone)]
pub struct Storage {
    data_dir: PathBuf,
}

impl Default for Storage {
    fn default() -> Self {
        Self::new(DEFAULT_DATA_DIR)
    }
}

impl Storage {
    pub fn new(data_dir: impl Into<PathBuf>) -> Self {
        Self {
            data_dir: data_dir.into(),
        }
    }

    pub fn with_dir(data_dir: impl Into<PathBuf>) -> Self {
        Self::new(data_dir)
    }

    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    pub fn db_path(&self) -> PathBuf {
        self.data_dir.join(DB_FILE)
    }

    pub fn settings_path(&self) -> PathBuf {
        self.data_dir.join(SETTINGS_FILE)
    }

    pub fn plans_path(&self) -> PathBuf {
        self.data_dir.join(PLANS_FILE)
    }

    pub fn gemini_models_path(&self) -> PathBuf {
        self.data_dir.join(GEMINI_MODELS_FILE)
    }

    pub fn skills_path(&self) -> PathBuf {
        self.data_dir.join(SKILLS_FILE)
    }

    fn ensure_dir(&self) -> Result<()> {
        fs::create_dir_all(&self.data_dir).with_context(|| {
            format!(
                "Failed to create data directory '{}'",
                self.data_dir.display()
            )
        })
    }

    fn open_db(&self) -> Result<Connection> {
        self.ensure_dir()?;
        let db_path = self.db_path();
        let mut conn = Connection::open(&db_path)
            .with_context(|| format!("Failed to open SQLite database '{}'", db_path.display()))?;
        conn.busy_timeout(Duration::from_secs(5))
            .context("Failed to configure SQLite busy_timeout")?;
        conn.execute_batch("PRAGMA journal_mode = WAL; PRAGMA foreign_keys = ON;")
            .context("Failed to configure SQLite PRAGMAs")?;
        Self::init_schema(&conn)?;
        self.migrate_legacy_json_if_needed(&mut conn)?;
        Self::migrate_cli_path_to_agy_if_needed(&conn)?;
        Self::seed_default_skills_if_needed(&conn)?;
        Ok(conn)
    }

    fn init_schema(conn: &Connection) -> Result<()> {
        conn.execute_batch(SCHEMA_SQL)
            .context("Failed to initialize SQLite schema")?;
        Self::ensure_column_exists(
            conn,
            "app_settings",
            "gemini_backend",
            "ALTER TABLE app_settings ADD COLUMN gemini_backend TEXT NOT NULL DEFAULT 'ApiKey'",
        )?;
        Self::ensure_column_exists(
            conn,
            "app_settings",
            "gemini_cli_path",
            "ALTER TABLE app_settings ADD COLUMN gemini_cli_path TEXT NOT NULL DEFAULT 'agy'",
        )?;
        Self::ensure_column_exists(
            conn,
            "app_settings",
            "cli_system_prompt_metadata",
            "ALTER TABLE app_settings ADD COLUMN cli_system_prompt_metadata TEXT NOT NULL DEFAULT ''",
        )?;
        Self::ensure_column_exists(
            conn,
            "app_settings",
            "cli_enable_video_pass",
            "ALTER TABLE app_settings ADD COLUMN cli_enable_video_pass INTEGER NOT NULL DEFAULT 1",
        )?;
        Self::ensure_column_exists(
            conn,
            "app_settings",
            "cli_system_prompt_video",
            "ALTER TABLE app_settings ADD COLUMN cli_system_prompt_video TEXT NOT NULL DEFAULT ''",
        )?;
        Self::ensure_column_exists(
            conn,
            "app_settings",
            "tts_engine",
            "ALTER TABLE app_settings ADD COLUMN tts_engine TEXT NOT NULL DEFAULT 'cit_voice_studio'",
        )?;
        Self::ensure_column_exists(
            conn,
            "app_settings",
            "cit_voice_url",
            "ALTER TABLE app_settings ADD COLUMN cit_voice_url TEXT NOT NULL DEFAULT 'http://127.0.0.1:8001'",
        )?;
        Self::ensure_column_exists(
            conn,
            "app_settings",
            "tts_speed",
            "ALTER TABLE app_settings ADD COLUMN tts_speed REAL NOT NULL DEFAULT 1.0",
        )?;
        Self::ensure_column_exists(
            conn,
            "app_settings",
            "redis_enabled",
            "ALTER TABLE app_settings ADD COLUMN redis_enabled INTEGER NOT NULL DEFAULT 1",
        )?;
        Self::ensure_column_exists(
            conn,
            "app_settings",
            "redis_url",
            "ALTER TABLE app_settings ADD COLUMN redis_url TEXT NOT NULL DEFAULT 'redis://127.0.0.1:6379'",
        )?;
        Self::ensure_column_exists(
            conn,
            "app_settings",
            "redis_password",
            "ALTER TABLE app_settings ADD COLUMN redis_password TEXT NOT NULL DEFAULT ''",
        )?;
        Self::ensure_column_exists(
            conn,
            "app_settings",
            "minimize_to_tray",
            "ALTER TABLE app_settings ADD COLUMN minimize_to_tray INTEGER NOT NULL DEFAULT 1",
        )?;
        Self::ensure_column_exists(
            conn,
            "series_plans",
            "start_date",
            "ALTER TABLE series_plans ADD COLUMN start_date TEXT NOT NULL DEFAULT ''",
        )?;
        Self::ensure_column_exists(
            conn,
            "series_plans",
            "default_publish_time",
            "ALTER TABLE series_plans ADD COLUMN default_publish_time TEXT NOT NULL DEFAULT '19:00'",
        )?;
        Self::ensure_column_exists(
            conn,
            "series_plans",
            "youtube_playlist_id",
            "ALTER TABLE series_plans ADD COLUMN youtube_playlist_id TEXT",
        )?;
        Self::ensure_column_exists(
            conn,
            "episodes",
            "scheduled_time",
            "ALTER TABLE episodes ADD COLUMN scheduled_time TEXT NOT NULL DEFAULT '19:00'",
        )?;
        Self::ensure_column_exists(
            conn,
            "episodes",
            "slides_json",
            "ALTER TABLE episodes ADD COLUMN slides_json TEXT NOT NULL DEFAULT '[]'",
        )?;
        Self::ensure_column_exists(
            conn,
            "episodes",
            "thumbnail_path",
            "ALTER TABLE episodes ADD COLUMN thumbnail_path TEXT",
        )?;
        Self::ensure_column_exists(
            conn,
            "app_settings",
            "tiktok_client_key",
            "ALTER TABLE app_settings ADD COLUMN tiktok_client_key TEXT NOT NULL DEFAULT ''",
        )?;
        Self::ensure_column_exists(
            conn,
            "app_settings",
            "tiktok_client_secret",
            "ALTER TABLE app_settings ADD COLUMN tiktok_client_secret TEXT NOT NULL DEFAULT ''",
        )?;
        Self::ensure_column_exists(
            conn,
            "app_settings",
            "tiktok_access_token",
            "ALTER TABLE app_settings ADD COLUMN tiktok_access_token TEXT NOT NULL DEFAULT ''",
        )?;
        Self::ensure_column_exists(
            conn,
            "app_settings",
            "tiktok_refresh_token",
            "ALTER TABLE app_settings ADD COLUMN tiktok_refresh_token TEXT NOT NULL DEFAULT ''",
        )?;
        Self::ensure_column_exists(
            conn,
            "app_settings",
            "tiktok_open_id",
            "ALTER TABLE app_settings ADD COLUMN tiktok_open_id TEXT NOT NULL DEFAULT ''",
        )?;
        Self::ensure_column_exists(
            conn,
            "app_settings",
            "tiktok_display_name",
            "ALTER TABLE app_settings ADD COLUMN tiktok_display_name TEXT NOT NULL DEFAULT ''",
        )?;
        Self::ensure_column_exists(
            conn,
            "app_settings",
            "tiktok_avatar_url",
            "ALTER TABLE app_settings ADD COLUMN tiktok_avatar_url TEXT NOT NULL DEFAULT ''",
        )?;
        Self::ensure_column_exists(
            conn,
            "app_settings",
            "tiktok_auto_publish",
            "ALTER TABLE app_settings ADD COLUMN tiktok_auto_publish INTEGER NOT NULL DEFAULT 0",
        )?;
        Self::ensure_column_exists(
            conn,
            "episodes",
            "video_format",
            "ALTER TABLE episodes ADD COLUMN video_format TEXT NOT NULL DEFAULT '16x9'",
        )?;
        Self::ensure_column_exists(
            conn,
            "episodes",
            "vertical_video_path",
            "ALTER TABLE episodes ADD COLUMN vertical_video_path TEXT",
        )?;
        Self::ensure_column_exists(
            conn,
            "episodes",
            "tiktok_publish_id",
            "ALTER TABLE episodes ADD COLUMN tiktok_publish_id TEXT",
        )?;
        Self::ensure_column_exists(
            conn,
            "episodes",
            "tiktok_published_at",
            "ALTER TABLE episodes ADD COLUMN tiktok_published_at TEXT",
        )?;
        Self::ensure_column_exists(
            conn,
            "ai_skills",
            "aspect_ratio",
            "ALTER TABLE ai_skills ADD COLUMN aspect_ratio TEXT NOT NULL DEFAULT 'all'",
        )?;
        Self::ensure_column_exists(
            conn,
            "ai_skills",
            "style",
            "ALTER TABLE ai_skills ADD COLUMN style TEXT NOT NULL DEFAULT 'general'",
        )?;
        Ok(())
    }

    fn ensure_column_exists(
        conn: &Connection,
        table: &str,
        column: &str,
        alter_sql: &str,
    ) -> Result<()> {
        let mut stmt = conn
            .prepare(&format!("PRAGMA table_info({table})"))
            .with_context(|| format!("Failed to inspect schema for table '{table}'"))?;
        let exists = stmt
            .query_map([], |row| row.get::<_, String>(1))
            .with_context(|| format!("Failed to read table_info for '{table}'"))?
            .filter_map(Result::ok)
            .any(|name| name.eq_ignore_ascii_case(column));
        if !exists {
            conn.execute(alter_sql, [])
                .with_context(|| format!("Failed to add column '{column}' to table '{table}'"))?;
        }
        Ok(())
    }

    fn get_meta(conn: &Connection, key: &str) -> Result<Option<String>> {
        conn.query_row(
            "SELECT value FROM app_meta WHERE key = ?1",
            params![key],
            |row| row.get(0),
        )
        .optional()
        .with_context(|| format!("Failed to read app_meta key '{key}'"))
    }

    fn set_meta(conn: &Connection, key: &str, value: &str) -> Result<()> {
        conn.execute(
            "INSERT INTO app_meta (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )
        .with_context(|| format!("Failed to write app_meta key '{key}'"))?;
        Ok(())
    }

    pub fn load_paused_session(&self) -> Option<PausedSession> {
        let conn = self.open_db().ok()?;
        let raw = Self::get_meta(&conn, "paused_session_json").ok()??;
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return None;
        }
        serde_json::from_str::<PausedSession>(trimmed).ok()
    }

    pub fn save_paused_session(&self, session: Option<&PausedSession>) -> Result<()> {
        let conn = self.open_db()?;
        match session {
            Some(s) => {
                let json = serde_json::to_string(s)
                    .context("Failed to serialize PausedSession")?;
                Self::set_meta(&conn, "paused_session_json", &json)?;
            }
            None => {
                conn.execute(
                    "DELETE FROM app_meta WHERE key = ?1",
                    params!["paused_session_json"],
                )
                .context("Failed to clear paused_session_json from app_meta")?;
            }
        }
        Ok(())
    }

    fn table_is_empty(conn: &Connection, table: &str) -> Result<bool> {
        let count: i64 = conn
            .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| {
                row.get(0)
            })
            .with_context(|| format!("Failed to count rows in '{table}'"))?;
        Ok(count == 0)
    }

    fn migrate_legacy_json_if_needed(&self, conn: &mut Connection) -> Result<()> {
        // 1. Migrate legacy settings.json
        if Self::get_meta(conn, META_MIGRATED_SETTINGS)?.is_none()
            && Self::table_is_empty(conn, "app_settings")?
        {
            let legacy_path = self.settings_path();
            if legacy_path.exists() {
                if let Ok(raw) = fs::read_to_string(&legacy_path) {
                    if let Ok(settings) = serde_json::from_str::<AppSettings>(&raw) {
                        Self::write_settings_conn(conn, &settings)?;
                        Self::set_meta(conn, META_MIGRATED_SETTINGS, "1")?;
                    }
                }
            }
        }

        // 2. Migrate legacy plans.json
        if Self::get_meta(conn, META_MIGRATED_PLANS)?.is_none()
            && Self::table_is_empty(conn, "series_plans")?
        {
            let legacy_path = self.plans_path();
            if legacy_path.exists() {
                if let Ok(raw) = fs::read_to_string(&legacy_path) {
                    if let Ok(plans) = serde_json::from_str::<Vec<SeriesPlan>>(&raw) {
                        Self::write_plans_conn(conn, &plans)?;
                        Self::set_meta(conn, META_MIGRATED_PLANS, "1")?;
                    }
                }
            }
        }

        // 3. Migrate legacy gemini_models.json
        if Self::get_meta(conn, META_MIGRATED_GEMINI_MODELS)?.is_none()
            && Self::table_is_empty(conn, "gemini_models")?
        {
            let legacy_path = self.gemini_models_path();
            if legacy_path.exists() {
                if let Ok(raw) = fs::read_to_string(&legacy_path) {
                    if let Ok(cache) = serde_json::from_str::<GeminiModelCache>(&raw) {
                        Self::write_gemini_models_conn(conn, &cache)?;
                        Self::set_meta(conn, META_MIGRATED_GEMINI_MODELS, "1")?;
                    }
                }
            }
        }

        // 4. Migrate legacy skills.json
        if Self::get_meta(conn, META_MIGRATED_SKILLS)?.is_none()
            && Self::table_is_empty(conn, "ai_skills")?
        {
            let legacy_path = self.skills_path();
            if legacy_path.exists() {
                if let Ok(raw) = fs::read_to_string(&legacy_path) {
                    if let Ok(skills) = serde_json::from_str::<Vec<AiSkill>>(&raw) {
                        Self::write_skills_conn(conn, &skills)?;
                        Self::set_meta(conn, META_MIGRATED_SKILLS, "1")?;
                    }
                }
            }
        }

        Ok(())
    }

    fn migrate_cli_path_to_agy_if_needed(conn: &Connection) -> Result<()> {
        if Self::get_meta(conn, META_MIGRATED_CLI_PATH_TO_AGY)?.is_some() {
            return Ok(());
        }

        conn.execute(
            "UPDATE app_settings
             SET gemini_cli_path = ?1
             WHERE id = 1 AND lower(trim(gemini_cli_path)) = 'gemini'",
            params![DEFAULT_GEMINI_CLI_PATH],
        )
        .context("Failed to migrate default gemini_cli_path from 'gemini' to 'agy'")?;

        let default_meta_prompt = default_cli_system_prompt_metadata();
        conn.execute(
            "UPDATE app_settings
             SET cli_system_prompt_metadata = ?1
             WHERE id = 1 AND trim(cli_system_prompt_metadata) = ''",
            params![default_meta_prompt],
        )
        .context("Failed to seed default cli_system_prompt_metadata")?;

        let default_video_prompt = default_cli_system_prompt_video();
        conn.execute(
            "UPDATE app_settings
             SET cli_system_prompt_video = ?1
             WHERE id = 1 AND trim(cli_system_prompt_video) = ''",
            params![default_video_prompt],
        )
        .context("Failed to seed default cli_system_prompt_video")?;

        Self::set_meta(conn, META_MIGRATED_CLI_PATH_TO_AGY, "1")?;
        Ok(())
    }

    pub fn default_remotion_video_skill() -> AiSkill {
        AiSkill {
            id: DEFAULT_REMOTION_SKILL_ID.to_string(),
            name: "Remotion 16:9 Tech-Explainer Studio".to_string(),
            description: DEFAULT_REMOTION_SKILL_DESCRIPTION.to_string(),
            content: DEFAULT_REMOTION_SKILL_CONTENT.trim().to_string(),
            source_url: Some(DEFAULT_REMOTION_SKILL_URL.to_string()),
            scope: SkillScope::Both,
            aspect_ratio: SkillAspectRatio::Landscape16x9,
            style: SkillStyle::DarkWhiteboard,
            enabled: true,
            updated_at: Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
        }
    }

    pub fn default_vertical_remotion_skill() -> AiSkill {
        AiSkill {
            id: DEFAULT_VERTICAL_REMOTION_SKILL_ID.to_string(),
            name: "Remotion 9:16 TikTok & Shorts Studio".to_string(),
            description: DEFAULT_VERTICAL_REMOTION_SKILL_DESCRIPTION.to_string(),
            content: DEFAULT_VERTICAL_REMOTION_SKILL_CONTENT.trim().to_string(),
            source_url: None,
            scope: SkillScope::Scripting,
            aspect_ratio: SkillAspectRatio::Portrait9x16,
            style: SkillStyle::DarkWhiteboard,
            enabled: true,
            updated_at: Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
        }
    }

    fn seed_default_skills_if_needed(conn: &Connection) -> Result<()> {
        if Self::get_meta(conn, META_SEEDED_DEFAULT_REMOTION_SKILL_V4)?.is_none() {
            let skill = Self::default_remotion_video_skill();
            let existing_id: Option<String> = conn
                .query_row(
                    "SELECT id FROM ai_skills WHERE id = ?1",
                    params![&skill.id],
                    |row| row.get(0),
                )
                .optional()
                .context("Failed to check existing default Remotion skill row")?;

            if existing_id.is_some() {
                conn.execute(
                    "UPDATE ai_skills
                     SET name = ?1, description = ?2, content = ?3, aspect_ratio = ?4, style = ?5, updated_at = ?6
                     WHERE id = ?7",
                    params![
                        skill.name,
                        skill.description,
                        skill.content,
                        skill.aspect_ratio.as_db_str(),
                        skill.style.as_db_str(),
                        skill.updated_at,
                        skill.id,
                    ],
                )
                .context("Failed to upgrade default Remotion 16:9 AI skill to v4")?;
            } else {
                let max_order: Option<i64> = conn
                    .query_row("SELECT MAX(sort_order) FROM ai_skills", [], |row| {
                        row.get(0)
                    })
                    .context("Failed to compute sort_order for default Remotion skill")?;
                let sort_order = max_order.map(|m| m + 1).unwrap_or(0);

                conn.execute(
                    "INSERT OR IGNORE INTO ai_skills (
                        id, name, description, content, source_url, scope, aspect_ratio, style, enabled, updated_at, sort_order
                    ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                    params![
                        skill.id,
                        skill.name,
                        skill.description,
                        skill.content,
                        skill.source_url,
                        skill_scope_to_db(skill.scope),
                        skill.aspect_ratio.as_db_str(),
                        skill.style.as_db_str(),
                        if skill.enabled { 1i64 } else { 0i64 },
                        skill.updated_at,
                        sort_order,
                    ],
                )
                .context("Failed to seed default Remotion 16:9 AI skill")?;
            }

            Self::set_meta(conn, META_SEEDED_DEFAULT_REMOTION_SKILL, "1")?;
            Self::set_meta(conn, META_SEEDED_DEFAULT_REMOTION_SKILL_V2, "1")?;
            Self::set_meta(conn, META_SEEDED_DEFAULT_REMOTION_SKILL_V3, "1")?;
            Self::set_meta(conn, META_SEEDED_DEFAULT_REMOTION_SKILL_V4, "1")?;
        }

        if Self::get_meta(conn, META_SEEDED_DEFAULT_VERTICAL_SKILL_V1)?.is_none() {
            // Ensure existing default 16:9 skill is tagged as 16:9 + DarkWhiteboard.
            conn.execute(
                "UPDATE ai_skills
                 SET aspect_ratio = ?1, style = ?2
                 WHERE id = ?3 AND aspect_ratio = 'all'",
                params![
                    SkillAspectRatio::Landscape16x9.as_db_str(),
                    SkillStyle::DarkWhiteboard.as_db_str(),
                    DEFAULT_REMOTION_SKILL_ID,
                ],
            )
            .context("Failed to classify default 16:9 Remotion skill")?;

            let vskill = Self::default_vertical_remotion_skill();
            let max_order: Option<i64> = conn
                .query_row("SELECT MAX(sort_order) FROM ai_skills", [], |row| {
                    row.get(0)
                })
                .context("Failed to compute sort_order for default vertical skill")?;
            let sort_order = max_order.map(|m| m + 1).unwrap_or(0);

            conn.execute(
                "INSERT OR IGNORE INTO ai_skills (
                    id, name, description, content, source_url, scope, aspect_ratio, style, enabled, updated_at, sort_order
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                params![
                    vskill.id,
                    vskill.name,
                    vskill.description,
                    vskill.content,
                    vskill.source_url,
                    skill_scope_to_db(vskill.scope),
                    vskill.aspect_ratio.as_db_str(),
                    vskill.style.as_db_str(),
                    if vskill.enabled { 1i64 } else { 0i64 },
                    vskill.updated_at,
                    sort_order,
                ],
            )
            .context("Failed to seed default 9:16 vertical Remotion AI skill")?;

            Self::set_meta(conn, META_SEEDED_DEFAULT_VERTICAL_SKILL_V1, "1")?;
        }

        Ok(())
    }

    fn write_settings_conn(conn: &Connection, settings: &AppSettings) -> Result<()> {
        conn.execute(
            "INSERT INTO app_settings (
                id, gemini_backend, gemini_cli_path,
                cli_system_prompt_metadata, cli_enable_video_pass, cli_system_prompt_video,
                gemini_api_key, gemini_model, youtube_api_key,
                youtube_credentials_path, youtube_client_id, youtube_client_secret,
                youtube_refresh_token, youtube_access_token, youtube_channel_name,
                default_privacy, output_dir, ffmpeg_path,
                tts_engine, cit_voice_url, tts_speed, tts_voice, dry_run,
                redis_enabled, redis_url, redis_password, minimize_to_tray,
                tiktok_client_key, tiktok_client_secret, tiktok_access_token,
                tiktok_refresh_token, tiktok_open_id, tiktok_display_name,
                tiktok_avatar_url, tiktok_auto_publish
            ) VALUES (
                1, ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25, ?26, ?27, ?28, ?29, ?30, ?31, ?32, ?33, ?34
            )
            ON CONFLICT(id) DO UPDATE SET
                gemini_backend = excluded.gemini_backend,
                gemini_cli_path = excluded.gemini_cli_path,
                cli_system_prompt_metadata = excluded.cli_system_prompt_metadata,
                cli_enable_video_pass = excluded.cli_enable_video_pass,
                cli_system_prompt_video = excluded.cli_system_prompt_video,
                gemini_api_key = excluded.gemini_api_key,
                gemini_model = excluded.gemini_model,
                youtube_api_key = excluded.youtube_api_key,
                youtube_credentials_path = excluded.youtube_credentials_path,
                youtube_client_id = excluded.youtube_client_id,
                youtube_client_secret = excluded.youtube_client_secret,
                youtube_refresh_token = excluded.youtube_refresh_token,
                youtube_access_token = excluded.youtube_access_token,
                youtube_channel_name = excluded.youtube_channel_name,
                default_privacy = excluded.default_privacy,
                output_dir = excluded.output_dir,
                ffmpeg_path = excluded.ffmpeg_path,
                tts_engine = excluded.tts_engine,
                cit_voice_url = excluded.cit_voice_url,
                tts_speed = excluded.tts_speed,
                tts_voice = excluded.tts_voice,
                dry_run = excluded.dry_run,
                redis_enabled = excluded.redis_enabled,
                redis_url = excluded.redis_url,
                redis_password = excluded.redis_password,
                minimize_to_tray = excluded.minimize_to_tray,
                tiktok_client_key = excluded.tiktok_client_key,
                tiktok_client_secret = excluded.tiktok_client_secret,
                tiktok_access_token = excluded.tiktok_access_token,
                tiktok_refresh_token = excluded.tiktok_refresh_token,
                tiktok_open_id = excluded.tiktok_open_id,
                tiktok_display_name = excluded.tiktok_display_name,
                tiktok_avatar_url = excluded.tiktok_avatar_url,
                tiktok_auto_publish = excluded.tiktok_auto_publish",
            params![
                gemini_backend_to_db(settings.gemini_backend),
                settings.gemini_cli_path,
                settings.cli_system_prompt_metadata,
                if settings.cli_enable_video_pass { 1i64 } else { 0i64 },
                settings.cli_system_prompt_video,
                settings.gemini_api_key,
                settings.gemini_model,
                settings.youtube_api_key,
                settings.youtube_credentials_path,
                settings.youtube_client_id,
                settings.youtube_client_secret,
                settings.youtube_refresh_token,
                settings.youtube_access_token,
                settings.youtube_channel_name,
                privacy_to_db(settings.default_privacy),
                settings.output_dir,
                settings.ffmpeg_path,
                tts_engine_to_db(settings.tts_engine),
                settings.cit_voice_url,
                settings.tts_speed as f64,
                settings.tts_voice,
                if settings.dry_run { 1i64 } else { 0i64 },
                if settings.redis_enabled { 1i64 } else { 0i64 },
                settings.redis_url,
                settings.redis_password,
                if settings.minimize_to_tray { 1i64 } else { 0i64 },
                settings.tiktok_client_key,
                settings.tiktok_client_secret,
                settings.tiktok_access_token,
                settings.tiktok_refresh_token,
                settings.tiktok_open_id,
                settings.tiktok_display_name,
                settings.tiktok_avatar_url,
                if settings.tiktok_auto_publish { 1i64 } else { 0i64 },
            ],
        )
        .context("Failed to save AppSettings to SQLite")?;
        Self::set_meta(conn, META_MIGRATED_SETTINGS, "1")?;
        Ok(())
    }

    fn insert_plan_and_episodes(
        tx: &rusqlite::Transaction<'_>,
        plan: &SeriesPlan,
        sort_order: i64,
    ) -> Result<()> {
        tx.execute(
            "INSERT INTO series_plans (
                id, name, created_at, is_active, topic, min_episodes,
                min_duration_mins, max_duration_mins, episodes_per_day,
                start_date, default_publish_time, language, extra_instructions,
                youtube_playlist_id, sort_order
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)
            ON CONFLICT(id) DO UPDATE SET
                name = excluded.name,
                created_at = excluded.created_at,
                is_active = excluded.is_active,
                topic = excluded.topic,
                min_episodes = excluded.min_episodes,
                min_duration_mins = excluded.min_duration_mins,
                max_duration_mins = excluded.max_duration_mins,
                episodes_per_day = excluded.episodes_per_day,
                start_date = excluded.start_date,
                default_publish_time = excluded.default_publish_time,
                language = excluded.language,
                extra_instructions = excluded.extra_instructions,
                youtube_playlist_id = excluded.youtube_playlist_id,
                sort_order = excluded.sort_order",
            params![
                plan.id,
                plan.name,
                plan.created_at,
                if plan.is_active { 1i64 } else { 0i64 },
                plan.request.topic,
                plan.request.min_episodes as i64,
                plan.request.min_duration_mins as i64,
                plan.request.max_duration_mins as i64,
                plan.request.episodes_per_day as i64,
                plan.request.start_date,
                plan.request.default_publish_time,
                plan.request.language,
                plan.request.extra_instructions,
                plan.youtube_playlist_id.as_deref(),
                sort_order,
            ],
        )
        .with_context(|| format!("Failed to upsert series_plan '{}'", plan.id))?;

        tx.execute("DELETE FROM episodes WHERE plan_id = ?1", params![plan.id])
            .with_context(|| format!("Failed to clear episodes for plan '{}'", plan.id))?;

        let mut ep_stmt = tx
            .prepare(
                "INSERT INTO episodes (
                    id, plan_id, idx, title, description, tags_json,
                    content_outline, narration_script, slides_json, target_duration_mins,
                    scheduled_date, scheduled_time, status, video_format, video_path,
                    vertical_video_path, thumbnail_path, youtube_video_id, youtube_url,
                    published_at, tiktok_publish_id, tiktok_published_at, error_message
                ) VALUES (
                    ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23
                )",
            )
            .context("Failed to prepare episode insert statement")?;

        for ep in &plan.episodes {
            let tags_json =
                serde_json::to_string(&ep.tags).context("Failed to serialize episode tags")?;
            let slides_json =
                serde_json::to_string(&ep.slides).context("Failed to serialize episode slides")?;
            ep_stmt
                .execute(params![
                    ep.id,
                    plan.id,
                    ep.index as i64,
                    ep.title,
                    ep.description,
                    tags_json,
                    ep.content_outline,
                    ep.narration_script,
                    slides_json,
                    ep.target_duration_mins as f64,
                    ep.scheduled_date,
                    ep.scheduled_time,
                    episode_status_to_db(ep.status),
                    ep.video_format.as_db_str(),
                    ep.video_path,
                    ep.vertical_video_path,
                    ep.thumbnail_path,
                    ep.youtube_video_id,
                    ep.youtube_url,
                    ep.published_at,
                    ep.tiktok_publish_id,
                    ep.tiktok_published_at,
                    ep.error_message,
                ])
                .with_context(|| format!("Failed to insert episode '{}'", ep.id))?;
        }

        Ok(())
    }

    fn write_plans_conn(conn: &mut Connection, plans: &[SeriesPlan]) -> Result<()> {
        let tx = conn
            .transaction()
            .context("Failed to begin SQLite transaction for save_plans")?;
        tx.execute("DELETE FROM series_plans", [])
            .context("Failed to clear series_plans table")?;
        for (order, plan) in plans.iter().enumerate() {
            Self::insert_plan_and_episodes(&tx, plan, order as i64)?;
        }
        Self::set_meta(&tx, META_MIGRATED_PLANS, "1")?;
        tx.commit()
            .context("Failed to commit SQLite transaction for save_plans")?;
        Ok(())
    }

    fn read_plans_conn(conn: &Connection) -> Result<Vec<SeriesPlan>> {
        let mut plan_stmt = conn
            .prepare(
                "SELECT id, name, created_at, is_active, topic, min_episodes,
                        min_duration_mins, max_duration_mins, episodes_per_day,
                        start_date, default_publish_time, language, extra_instructions,
                        youtube_playlist_id
                 FROM series_plans
                 ORDER BY sort_order ASC, rowid ASC",
            )
            .context("Failed to prepare series_plans query")?;

        let mut ep_stmt = conn
            .prepare(
                "SELECT id, idx, title, description, tags_json, content_outline,
                        narration_script, slides_json, target_duration_mins, scheduled_date,
                        scheduled_time, status, video_format, video_path, vertical_video_path,
                        thumbnail_path, youtube_video_id, youtube_url, published_at,
                        tiktok_publish_id, tiktok_published_at, error_message
                 FROM episodes
                 WHERE plan_id = ?1
                 ORDER BY idx ASC, rowid ASC",
            )
            .context("Failed to prepare episodes query")?;

        let plan_rows = plan_stmt
            .query_map([], |row| {
                let is_active: i64 = row.get(3)?;
                let min_episodes: i64 = row.get(5)?;
                let min_duration_mins: i64 = row.get(6)?;
                let max_duration_mins: i64 = row.get(7)?;
                let episodes_per_day: i64 = row.get(8)?;
                Ok(SeriesPlan {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    created_at: row.get(2)?,
                    is_active: is_active != 0,
                    request: PlanRequest {
                        topic: row.get(4)?,
                        min_episodes: min_episodes.max(0) as usize,
                        min_duration_mins: min_duration_mins.max(0) as u32,
                        max_duration_mins: max_duration_mins.max(0) as u32,
                        episodes_per_day: episodes_per_day.max(0) as u32,
                        start_date: row.get(9)?,
                        default_publish_time: row.get(10)?,
                        language: row.get(11)?,
                        extra_instructions: row.get(12)?,
                    },
                    episodes: Vec::new(),
                    youtube_playlist_id: row.get(13)?,
                })
            })
            .context("Failed to query series_plans")?;

        let mut plans = Vec::new();
        for plan_res in plan_rows {
            let mut plan = plan_res.context("Failed to map series_plan row")?;
            let ep_rows = ep_stmt
                .query_map(params![&plan.id], |row| {
                    let idx: i64 = row.get(1)?;
                    let tags_json: String = row.get(4)?;
                    let tags: Vec<String> = serde_json::from_str(&tags_json).unwrap_or_default();
                    let slides_json: String = row.get(7)?;
                    let slides: Vec<SlideSpec> =
                        serde_json::from_str(&slides_json).unwrap_or_default();
                    let target_dur: f64 = row.get(8)?;
                    let status_str: String = row.get(11)?;
                    let video_format_str: String = row.get(12)?;
                    Ok(Episode {
                        id: row.get(0)?,
                        index: idx.max(0) as usize,
                        title: row.get(2)?,
                        description: row.get(3)?,
                        tags,
                        content_outline: row.get(5)?,
                        narration_script: row.get(6)?,
                        slides,
                        target_duration_mins: target_dur as f32,
                        scheduled_date: row.get(9)?,
                        scheduled_time: row.get(10)?,
                        status: episode_status_from_db(&status_str),
                        video_format: EpisodeVideoFormat::from_db_str(&video_format_str),
                        video_path: row.get(13)?,
                        vertical_video_path: row.get(14)?,
                        thumbnail_path: row.get(15)?,
                        youtube_video_id: row.get(16)?,
                        youtube_url: row.get(17)?,
                        published_at: row.get(18)?,
                        tiktok_publish_id: row.get(19)?,
                        tiktok_published_at: row.get(20)?,
                        error_message: row.get(21)?,
                    })
                })
                .with_context(|| format!("Failed to query episodes for plan '{}'", plan.id))?;

            for ep_res in ep_rows {
                plan.episodes
                    .push(ep_res.context("Failed to map episode row")?);
            }
            plans.push(plan);
        }

        Ok(plans)
    }

    fn write_gemini_models_conn(conn: &mut Connection, cache: &GeminiModelCache) -> Result<()> {
        let tx = conn
            .transaction()
            .context("Failed to begin SQLite transaction for save_gemini_models")?;
        tx.execute("DELETE FROM gemini_models", [])
            .context("Failed to clear gemini_models table")?;
        {
            let mut stmt = tx
                .prepare(
                    "INSERT INTO gemini_models (id, display_name, description, sort_order)
                     VALUES (?1, ?2, ?3, ?4)",
                )
                .context("Failed to prepare gemini_models insert")?;
            for (order, model) in cache.models.iter().enumerate() {
                stmt.execute(params![
                    model.id,
                    model.display_name,
                    model.description,
                    order as i64,
                ])
                .with_context(|| format!("Failed to insert gemini_model '{}'", model.id))?;
            }
        }
        Self::set_meta(&tx, META_GEMINI_MODELS_FETCHED_AT, &cache.fetched_at)?;
        Self::set_meta(&tx, META_MIGRATED_GEMINI_MODELS, "1")?;
        tx.commit()
            .context("Failed to commit SQLite transaction for save_gemini_models")?;
        Ok(())
    }

    fn write_skills_conn(conn: &mut Connection, skills: &[AiSkill]) -> Result<()> {
        let tx = conn
            .transaction()
            .context("Failed to begin SQLite transaction for save_skills")?;
        tx.execute("DELETE FROM ai_skills", [])
            .context("Failed to clear ai_skills table")?;
        {
            let mut stmt = tx
                .prepare(
                    "INSERT INTO ai_skills (
                        id, name, description, content, source_url, scope, aspect_ratio, style, enabled, updated_at, sort_order
                    ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                )
                .context("Failed to prepare ai_skills insert")?;
            for (order, skill) in skills.iter().enumerate() {
                stmt.execute(params![
                    skill.id,
                    skill.name,
                    skill.description,
                    skill.content,
                    skill.source_url,
                    skill_scope_to_db(skill.scope),
                    skill.aspect_ratio.as_db_str(),
                    skill.style.as_db_str(),
                    if skill.enabled { 1i64 } else { 0i64 },
                    skill.updated_at,
                    order as i64,
                ])
                .with_context(|| format!("Failed to insert ai_skill '{}'", skill.id))?;
            }
        }
        Self::set_meta(&tx, META_MIGRATED_SKILLS, "1")?;
        tx.commit()
            .context("Failed to commit SQLite transaction for save_skills")?;
        Ok(())
    }

    fn read_skills_conn(conn: &Connection) -> Result<Vec<AiSkill>> {
        let mut stmt = conn
            .prepare(
                "SELECT id, name, description, content, source_url, scope, aspect_ratio, style, enabled, updated_at
                 FROM ai_skills
                 ORDER BY sort_order ASC, rowid ASC",
            )
            .context("Failed to prepare ai_skills query")?;

        let rows = stmt
            .query_map([], |row| {
                let scope_str: String = row.get(5)?;
                let aspect_str: String = row.get(6)?;
                let style_str: String = row.get(7)?;
                let enabled: i64 = row.get(8)?;
                Ok(AiSkill {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    description: row.get(2)?,
                    content: row.get(3)?,
                    source_url: row.get(4)?,
                    scope: skill_scope_from_db(&scope_str),
                    aspect_ratio: SkillAspectRatio::from_db_str(&aspect_str),
                    style: SkillStyle::from_db_str(&style_str),
                    enabled: enabled != 0,
                    updated_at: row.get(9)?,
                })
            })
            .context("Failed to query ai_skills")?;

        let mut skills = Vec::new();
        for res in rows {
            skills.push(res.context("Failed to map ai_skill row")?);
        }
        Ok(skills)
    }

    pub fn load_settings(&self) -> Result<AppSettings> {
        let conn = self.open_db()?;
        let mut settings = conn
            .query_row(
                "SELECT gemini_backend, gemini_cli_path,
                        cli_system_prompt_metadata, cli_enable_video_pass, cli_system_prompt_video,
                        gemini_api_key, gemini_model,
                        youtube_api_key, youtube_credentials_path, youtube_client_id,
                        youtube_client_secret, youtube_refresh_token, youtube_access_token,
                        youtube_channel_name, default_privacy, output_dir, ffmpeg_path,
                        tts_engine, cit_voice_url, tts_speed, tts_voice, dry_run,
                        redis_enabled, redis_url, redis_password, minimize_to_tray,
                        tiktok_client_key, tiktok_client_secret, tiktok_access_token,
                        tiktok_refresh_token, tiktok_open_id, tiktok_display_name,
                        tiktok_avatar_url, tiktok_auto_publish
                 FROM app_settings
                 WHERE id = 1",
                [],
                |row| {
                    let gemini_backend_str: String = row.get(0)?;
                    let cli_enable_video_pass: i64 = row.get(3)?;
                    let privacy_str: String = row.get(14)?;
                    let tts_engine_str: String = row.get(17)?;
                    let tts_speed: f64 = row.get(19)?;
                    let dry_run: i64 = row.get(21)?;
                    let redis_enabled: i64 = row.get(22)?;
                    let minimize_to_tray: i64 = row.get(25)?;
                    let tiktok_auto_publish: i64 = row.get(33)?;
                    Ok(AppSettings {
                        gemini_backend: gemini_backend_from_db(&gemini_backend_str),
                        gemini_cli_path: row.get(1)?,
                        cli_system_prompt_metadata: row.get(2)?,
                        cli_enable_video_pass: cli_enable_video_pass != 0,
                        cli_system_prompt_video: row.get(4)?,
                        gemini_api_key: row.get(5)?,
                        gemini_model: row.get(6)?,
                        youtube_api_key: row.get(7)?,
                        youtube_credentials_path: row.get(8)?,
                        youtube_client_id: row.get(9)?,
                        youtube_client_secret: row.get(10)?,
                        youtube_refresh_token: row.get(11)?,
                        youtube_access_token: row.get(12)?,
                        youtube_channel_name: row.get(13)?,
                        default_privacy: privacy_from_db(&privacy_str),
                        output_dir: row.get(15)?,
                        ffmpeg_path: row.get(16)?,
                        tts_engine: tts_engine_from_db(&tts_engine_str),
                        cit_voice_url: row.get(18)?,
                        tts_speed: (tts_speed as f32).clamp(0.5, 2.0),
                        tts_voice: row.get(20)?,
                        dry_run: dry_run != 0,
                        redis_enabled: redis_enabled != 0,
                        redis_url: row.get(23)?,
                        redis_password: row.get(24)?,
                        minimize_to_tray: minimize_to_tray != 0,
                        tiktok_client_key: row.get(26)?,
                        tiktok_client_secret: row.get(27)?,
                        tiktok_access_token: row.get(28)?,
                        tiktok_refresh_token: row.get(29)?,
                        tiktok_open_id: row.get(30)?,
                        tiktok_display_name: row.get(31)?,
                        tiktok_avatar_url: row.get(32)?,
                        tiktok_auto_publish: tiktok_auto_publish != 0,
                    })
                },
            )
            .optional()
            .context("Failed to load AppSettings from SQLite")?
            .unwrap_or_default();

        // Auto-load YouTube OAuth2 client_id & client_secret from JSON credentials file if missing.
        let cred_path_str = settings.youtube_credentials_path.trim();
        if !cred_path_str.is_empty()
            && (settings.youtube_client_id.trim().is_empty()
                || settings.youtube_client_secret.trim().is_empty())
        {
            let cred_path = Path::new(cred_path_str);
            if cred_path.exists() {
                if let Ok(creds) = load_youtube_oauth_credentials_file(cred_path) {
                    if settings.youtube_client_id.trim().is_empty() {
                        settings.youtube_client_id = creds.client_id;
                    }
                    if settings.youtube_client_secret.trim().is_empty() {
                        settings.youtube_client_secret = creds.client_secret;
                    }
                }
            }
        }

        Ok(settings)
    }

    pub fn load_gemini_models(&self) -> GeminiModelCache {
        let Ok(conn) = self.open_db() else {
            return GeminiModelCache::default();
        };
        let Ok(mut stmt) = conn.prepare(
            "SELECT id, display_name, description
             FROM gemini_models
             ORDER BY sort_order ASC, rowid ASC",
        ) else {
            return GeminiModelCache::default();
        };

        let models = stmt
            .query_map([], |row| {
                Ok(GeminiModelInfo {
                    id: row.get(0)?,
                    display_name: row.get(1)?,
                    description: row.get(2)?,
                })
            })
            .ok()
            .map(|iter| iter.filter_map(Result::ok).collect::<Vec<_>>())
            .unwrap_or_default();

        let fetched_at = Self::get_meta(&conn, META_GEMINI_MODELS_FETCHED_AT)
            .ok()
            .flatten()
            .unwrap_or_default();

        GeminiModelCache { models, fetched_at }
    }

    pub fn save_gemini_models(&self, cache: &GeminiModelCache) -> Result<()> {
        let mut conn = self.open_db()?;
        Self::write_gemini_models_conn(&mut conn, cache)
    }

    pub fn save_settings(&self, settings: &AppSettings) -> Result<()> {
        let conn = self.open_db()?;
        Self::write_settings_conn(&conn, settings)
    }

    pub fn load_plans(&self) -> Result<Vec<SeriesPlan>> {
        let conn = self.open_db()?;
        Self::read_plans_conn(&conn)
    }

    pub fn save_plans(&self, plans: &[SeriesPlan]) -> Result<()> {
        let mut conn = self.open_db()?;
        Self::write_plans_conn(&mut conn, plans)
    }

    pub fn upsert_plan(&self, plan: &SeriesPlan) -> Result<Vec<SeriesPlan>> {
        let mut conn = self.open_db()?;
        let existing_order: Option<i64> = conn
            .query_row(
                "SELECT sort_order FROM series_plans WHERE id = ?1",
                params![plan.id],
                |row| row.get(0),
            )
            .optional()
            .context("Failed to check existing series_plan sort_order")?;

        let sort_order = match existing_order {
            Some(order) => order,
            None => {
                let max_order: Option<i64> = conn
                    .query_row("SELECT MAX(sort_order) FROM series_plans", [], |row| {
                        row.get(0)
                    })
                    .context("Failed to compute next series_plan sort_order")?;
                max_order.map(|m| m + 1).unwrap_or(0)
            }
        };

        let tx = conn
            .transaction()
            .context("Failed to begin SQLite transaction for upsert_plan")?;
        Self::insert_plan_and_episodes(&tx, plan, sort_order)?;
        Self::set_meta(&tx, META_MIGRATED_PLANS, "1")?;
        tx.commit()
            .context("Failed to commit SQLite transaction for upsert_plan")?;

        Self::read_plans_conn(&conn)
    }

    pub fn delete_plan(&self, plan_id: &str) -> Result<Vec<SeriesPlan>> {
        let conn = self.open_db()?;
        conn.execute("DELETE FROM series_plans WHERE id = ?1", params![plan_id])
            .with_context(|| format!("Failed to delete series_plan '{plan_id}'"))?;
        Self::set_meta(&conn, META_MIGRATED_PLANS, "1")?;
        Self::read_plans_conn(&conn)
    }

    pub fn load_skills(&self) -> Vec<AiSkill> {
        let Ok(conn) = self.open_db() else {
            return Vec::new();
        };
        Self::read_skills_conn(&conn).unwrap_or_default()
    }

    pub fn save_skills(&self, skills: &[AiSkill]) -> Result<()> {
        let mut conn = self.open_db()?;
        Self::write_skills_conn(&mut conn, skills)
    }

    pub fn upsert_skill(&self, skill: AiSkill) -> Result<Vec<AiSkill>> {
        let conn = self.open_db()?;
        let existing_order: Option<i64> = conn
            .query_row(
                "SELECT sort_order FROM ai_skills WHERE id = ?1",
                params![skill.id],
                |row| row.get(0),
            )
            .optional()
            .context("Failed to check existing ai_skill sort_order")?;

        let sort_order = match existing_order {
            Some(order) => order,
            None => {
                let max_order: Option<i64> = conn
                    .query_row("SELECT MAX(sort_order) FROM ai_skills", [], |row| {
                        row.get(0)
                    })
                    .context("Failed to compute next ai_skill sort_order")?;
                max_order.map(|m| m + 1).unwrap_or(0)
            }
        };

        conn.execute(
            "INSERT INTO ai_skills (
                id, name, description, content, source_url, scope, enabled, updated_at, sort_order
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
            ON CONFLICT(id) DO UPDATE SET
                name = excluded.name,
                description = excluded.description,
                content = excluded.content,
                source_url = excluded.source_url,
                scope = excluded.scope,
                enabled = excluded.enabled,
                updated_at = excluded.updated_at,
                sort_order = excluded.sort_order",
            params![
                skill.id,
                skill.name,
                skill.description,
                skill.content,
                skill.source_url,
                skill_scope_to_db(skill.scope),
                if skill.enabled { 1i64 } else { 0i64 },
                skill.updated_at,
                sort_order,
            ],
        )
        .with_context(|| format!("Failed to upsert ai_skill '{}'", skill.id))?;
        Self::set_meta(&conn, META_MIGRATED_SKILLS, "1")?;

        Self::read_skills_conn(&conn)
    }

    pub fn delete_skill(&self, skill_id: &str) -> Result<Vec<AiSkill>> {
        let conn = self.open_db()?;
        conn.execute("DELETE FROM ai_skills WHERE id = ?1", params![skill_id])
            .with_context(|| format!("Failed to delete ai_skill '{skill_id}'"))?;
        Self::set_meta(&conn, META_MIGRATED_SKILLS, "1")?;
        Self::read_skills_conn(&conn)
    }
}

/// Converts a GitHub web file URL (`https://github.com/{owner}/{repo}/blob/{branch}/{path}`)
/// into its raw content URL (`https://raw.githubusercontent.com/{owner}/{repo}/{branch}/{path}`).
/// Already-raw URLs and non-GitHub HTTP(S) URLs are returned unchanged (trimmed).
pub fn normalize_github_raw_url(url: &str) -> String {
    let trimmed = url.trim();
    let without_fragment = trimmed.split('#').next().unwrap_or(trimmed);

    let rest = without_fragment
        .strip_prefix("https://github.com/")
        .or_else(|| without_fragment.strip_prefix("http://github.com/"))
        .or_else(|| without_fragment.strip_prefix("https://www.github.com/"))
        .or_else(|| without_fragment.strip_prefix("http://www.github.com/"));

    if let Some(path_and_query) = rest {
        let path_only = path_and_query.split('?').next().unwrap_or(path_and_query);
        let segments: Vec<&str> = path_only.split('/').filter(|s| !s.is_empty()).collect();
        if segments.len() >= 5 && segments[2] == "blob" {
            let owner = segments[0];
            let repo = segments[1];
            let branch = segments[3];
            let file_path = segments[4..].join("/");
            return format!(
                "https://raw.githubusercontent.com/{owner}/{repo}/{branch}/{file_path}"
            );
        }
    }

    trimmed.to_string()
}

fn unquote_yaml_scalar(value: &str) -> String {
    let t = value.trim();
    if t.len() >= 2
        && ((t.starts_with('"') && t.ends_with('"')) || (t.starts_with('\'') && t.ends_with('\'')))
    {
        t[1..t.len() - 1].trim().to_string()
    } else {
        t.to_string()
    }
}

fn derive_name_from_source(source: &str) -> Option<String> {
    let clean = source.split('#').next().unwrap_or(source);
    let clean = clean.split('?').next().unwrap_or(clean);
    let segments: Vec<&str> = clean
        .split(['/', '\\'])
        .filter(|s| !s.trim().is_empty())
        .collect();
    let last = *segments.last()?;
    let stem = last
        .strip_suffix(".md")
        .or_else(|| last.strip_suffix(".MD"))
        .or_else(|| last.strip_suffix(".markdown"))
        .unwrap_or(last)
        .trim();

    if (stem.eq_ignore_ascii_case("SKILL") || stem.eq_ignore_ascii_case("README"))
        && segments.len() >= 2
    {
        let parent = segments[segments.len() - 2].trim();
        if !parent.is_empty() && !parent.contains(':') {
            return Some(parent.to_string());
        }
    }

    if stem.is_empty() {
        None
    } else {
        Some(stem.to_string())
    }
}

/// Parses an external Markdown skill file (e.g. `SKILL.md` with optional YAML frontmatter)
/// into an `AiSkill` with `enabled = true` and `scope = SkillScope::Both`.
pub fn parse_skill_markdown(raw: &str, source_url: Option<String>) -> AiSkill {
    let normalized = raw
        .strip_prefix('\u{feff}')
        .unwrap_or(raw)
        .replace("\r\n", "\n");
    let lines: Vec<&str> = normalized.lines().collect();

    let mut fm_name = String::new();
    let mut fm_description = String::new();
    let mut body_start_idx = 0usize;

    if lines.first().map(|l| l.trim()) == Some("---") {
        if let Some(close_rel) = lines[1..]
            .iter()
            .position(|l| matches!(l.trim(), "---" | "..."))
        {
            let fm_lines = &lines[1..=close_rel];
            let mut idx = 0usize;
            while idx < fm_lines.len() {
                let line = fm_lines[idx];
                let trimmed = line.trim();
                if trimmed.is_empty() || trimmed.starts_with('#') {
                    idx += 1;
                    continue;
                }

                if let Some((key, raw_val)) = trimmed.split_once(':') {
                    let key_lower = key.trim().to_ascii_lowercase();
                    let val_trim = raw_val.trim();

                    let parsed_val = if matches!(val_trim, ">" | ">-" | ">+" | "|" | "|-" | "|+") {
                        let is_folded = val_trim.starts_with('>');
                        let mut collected = Vec::new();
                        idx += 1;
                        while idx < fm_lines.len() {
                            let next_line = fm_lines[idx];
                            if next_line.starts_with(' ') || next_line.starts_with('\t') {
                                collected.push(next_line.trim());
                                idx += 1;
                            } else if next_line.trim().is_empty() {
                                collected.push("");
                                idx += 1;
                            } else {
                                break;
                            }
                        }
                        let joined = if is_folded {
                            collected
                                .into_iter()
                                .filter(|s| !s.is_empty())
                                .collect::<Vec<_>>()
                                .join(" ")
                        } else {
                            collected.join("\n").trim().to_string()
                        };
                        joined
                    } else {
                        idx += 1;
                        unquote_yaml_scalar(val_trim)
                    };

                    match key_lower.as_str() {
                        "name" | "title" if fm_name.is_empty() => fm_name = parsed_val,
                        "description" | "summary" if fm_description.is_empty() => {
                            fm_description = parsed_val
                        }
                        _ => {}
                    }
                } else {
                    idx += 1;
                }
            }

            body_start_idx = close_rel + 2;
        }
    }

    let content = if body_start_idx > 0 && body_start_idx <= lines.len() {
        lines[body_start_idx..].join("\n").trim().to_string()
    } else {
        normalized.trim().to_string()
    };

    let name = if !fm_name.is_empty() {
        fm_name
    } else if let Some(heading) = content
        .lines()
        .map(str::trim)
        .find(|l| l.starts_with("# "))
        .map(|l| l.trim_start_matches('#').trim().to_string())
        .filter(|h| !h.is_empty())
    {
        heading
    } else if let Some(from_src) = source_url.as_deref().and_then(derive_name_from_source) {
        from_src
    } else {
        "Custom AI Skill".to_string()
    };

    let description = if !fm_description.is_empty() {
        fm_description
    } else {
        content
            .lines()
            .map(str::trim)
            .find(|l| !l.is_empty() && !l.starts_with('#') && !l.starts_with("```"))
            .map(|l| l.chars().take(160).collect::<String>())
            .unwrap_or_default()
    };

    AiSkill {
        id: Uuid::new_v4().to_string(),
        name,
        description,
        content,
        source_url,
        scope: SkillScope::Both,
        aspect_ratio: SkillAspectRatio::All,
        style: SkillStyle::General,
        enabled: true,
        updated_at: Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
    }
}

pub fn load_settings() -> Result<AppSettings> {
    Storage::default().load_settings()
}

pub fn save_settings(settings: &AppSettings) -> Result<()> {
    Storage::default().save_settings(settings)
}

pub fn load_plans() -> Result<Vec<SeriesPlan>> {
    Storage::default().load_plans()
}

pub fn save_plans(plans: &[SeriesPlan]) -> Result<()> {
    Storage::default().save_plans(plans)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::GeminiModelInfo;
    use uuid::Uuid;

    #[test]
    fn save_and_load_gemini_models_roundtrip() {
        let temp_dir = std::env::temp_dir().join(format!("ays-test-{}", Uuid::new_v4()));
        let storage = Storage::new(&temp_dir);

        // Missing file returns empty cache cleanly
        let initial = storage.load_gemini_models();
        assert!(initial.models.is_empty());
        assert!(initial.fetched_at.is_empty());

        let cache = GeminiModelCache {
            models: vec![
                GeminiModelInfo {
                    id: "gemini-2.5-flash".to_string(),
                    display_name: "Gemini 2.5 Flash".to_string(),
                    description: "Fast multimodal model".to_string(),
                },
                GeminiModelInfo {
                    id: "gemini-2.5-pro".to_string(),
                    display_name: "Gemini 2.5 Pro".to_string(),
                    description: "Reasoning model".to_string(),
                },
            ],
            fetched_at: "2026-01-01 12:00:00".to_string(),
        };

        storage
            .save_gemini_models(&cache)
            .expect("save_gemini_models should succeed");
        let loaded = storage.load_gemini_models();
        assert_eq!(loaded, cache);

        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn parse_youtube_oauth_credentials_supports_installed_web_and_flat() {
        let installed_json = r#"{
            "installed": {
                "client_id": "dummy-installed.apps.googleusercontent.com",
                "client_secret": "dummy-installed-secret",
                "redirect_uris": ["http://localhost"]
            }
        }"#;
        let parsed_installed = parse_youtube_oauth_credentials_json(installed_json)
            .expect("installed format should parse");
        assert_eq!(
            parsed_installed.client_id,
            "dummy-installed.apps.googleusercontent.com"
        );
        assert_eq!(parsed_installed.client_secret, "dummy-installed-secret");
        assert_eq!(parsed_installed.redirect_uris, vec!["http://localhost"]);

        let web_json = r#"{
            "web": {
                "client_id": "dummy-web.apps.googleusercontent.com",
                "client_secret": "dummy-web-secret",
                "redirect_uris": ["http://127.0.0.1:8765/oauth2callback"]
            }
        }"#;
        let parsed_web =
            parse_youtube_oauth_credentials_json(web_json).expect("web format should parse");
        assert_eq!(parsed_web.client_id, "dummy-web.apps.googleusercontent.com");
        assert_eq!(parsed_web.client_secret, "dummy-web-secret");
        assert_eq!(
            parsed_web.redirect_uris,
            vec!["http://127.0.0.1:8765/oauth2callback"]
        );

        let flat_json = r#"{
            "client_id": "dummy-flat.apps.googleusercontent.com",
            "client_secret": "dummy-flat-secret"
        }"#;
        let parsed_flat =
            parse_youtube_oauth_credentials_json(flat_json).expect("flat format should parse");
        assert_eq!(
            parsed_flat.client_id,
            "dummy-flat.apps.googleusercontent.com"
        );
        assert_eq!(parsed_flat.client_secret, "dummy-flat-secret");
        assert!(parsed_flat.redirect_uris.is_empty());
    }

    #[test]
    fn normalize_github_raw_url_converts_blob_and_passes_through_raw() {
        let blob_url = "https://github.com/octocat/youtube-skills/blob/main/skills/seo/SKILL.md";
        assert_eq!(
            normalize_github_raw_url(blob_url),
            "https://raw.githubusercontent.com/octocat/youtube-skills/main/skills/seo/SKILL.md"
        );

        let blob_with_fragment =
            "https://github.com/octocat/repo/blob/dev/prompts/hook.md?plain=1#L12";
        assert_eq!(
            normalize_github_raw_url(blob_with_fragment),
            "https://raw.githubusercontent.com/octocat/repo/dev/prompts/hook.md"
        );

        let raw_url = "https://raw.githubusercontent.com/octocat/repo/main/SKILL.md";
        assert_eq!(normalize_github_raw_url(raw_url), raw_url);

        let other_url = "https://example.com/custom-skill.md";
        assert_eq!(normalize_github_raw_url(other_url), other_url);
    }

    #[test]
    fn parse_skill_markdown_handles_yaml_frontmatter_and_plain_heading() {
        let with_fm = r#"---
name: "youtube-viral-hooks"
description: >-
  Craft high-retention opening hooks
  for Vietnamese educational videos.
---

# Viral Hook Framework

- Open with a strong curiosity gap.
- Deliver the promise within 15 seconds.
"#;
        let skill = parse_skill_markdown(
            with_fm,
            Some("https://github.com/user/repo/blob/main/SKILL.md".to_string()),
        );
        assert_eq!(skill.name, "youtube-viral-hooks");
        assert_eq!(
            skill.description,
            "Craft high-retention opening hooks for Vietnamese educational videos."
        );
        assert!(skill.content.starts_with("# Viral Hook Framework"));
        assert!(skill.enabled);
        assert_eq!(skill.scope, SkillScope::Both);
        assert_eq!(
            skill.source_url.as_deref(),
            Some("https://github.com/user/repo/blob/main/SKILL.md")
        );

        let without_fm = "# Storytelling Rhythm\n\nKeep each section under 45 seconds.\n";
        let plain_skill = parse_skill_markdown(without_fm, None);
        assert_eq!(plain_skill.name, "Storytelling Rhythm");
        assert_eq!(
            plain_skill.description,
            "Keep each section under 45 seconds."
        );
        assert_eq!(
            plain_skill.content,
            "# Storytelling Rhythm\n\nKeep each section under 45 seconds."
        );
        assert!(plain_skill.enabled);
        assert_eq!(plain_skill.scope, SkillScope::Both);
    }

    #[test]
    fn storage_skills_save_load_upsert_delete_roundtrip() {
        let temp_dir = std::env::temp_dir().join(format!("ays-skills-test-{}", Uuid::new_v4()));
        let storage = Storage::new(&temp_dir);

        let initial_skills = storage.load_skills();
        assert_eq!(initial_skills.len(), 2);
        assert_eq!(initial_skills[0].id, DEFAULT_REMOTION_SKILL_ID);
        assert_eq!(initial_skills[1].id, DEFAULT_VERTICAL_REMOTION_SKILL_ID);

        let mut skill_a = AiSkill {
            id: "skill-a".to_string(),
            name: "SEO Optimizer".to_string(),
            description: "Boost CTR".to_string(),
            content: "Always include power words.".to_string(),
            source_url: Some("https://example.com/seo.md".to_string()),
            scope: SkillScope::Planning,
            enabled: true,
            updated_at: "2026-12-06 10:00:00".to_string(),
            ..AiSkill::default()
        };
        let skill_b = AiSkill {
            id: "skill-b".to_string(),
            name: "TTS Pacing".to_string(),
            description: "Natural pauses".to_string(),
            content: "Use short sentences.".to_string(),
            source_url: None,
            scope: SkillScope::Scripting,
            enabled: false,
            updated_at: "2026-12-06 10:05:00".to_string(),
            ..AiSkill::default()
        };

        storage
            .save_skills(&[skill_a.clone(), skill_b.clone()])
            .expect("save_skills should succeed");
        let loaded = storage.load_skills();
        assert_eq!(loaded, vec![skill_a.clone(), skill_b.clone()]);

        skill_a.description = "Updated description".to_string();
        let after_upsert = storage
            .upsert_skill(skill_a.clone())
            .expect("upsert_skill should succeed");
        assert_eq!(after_upsert.len(), 2);
        assert_eq!(after_upsert[0].description, "Updated description");

        let after_delete = storage
            .delete_skill("skill-a")
            .expect("delete_skill should succeed");
        assert_eq!(after_delete, vec![skill_b]);

        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn sqlite_storage_full_roundtrip_and_cascade_delete() {
        let temp_dir = std::env::temp_dir().join(format!("ays-sqlite-rt-{}", Uuid::new_v4()));
        let storage = Storage::with_dir(&temp_dir);

        // 1. Settings roundtrip
        let settings = AppSettings {
            gemini_backend: GeminiBackend::Cli,
            gemini_cli_path: "C:/bin/agy.exe".to_string(),
            cli_system_prompt_metadata: "Custom Pass 1 system prompt".to_string(),
            cli_enable_video_pass: false,
            cli_system_prompt_video: "Custom Pass 2 Remotion prompt".to_string(),
            gemini_api_key: "test-gemini-key".to_string(),
            gemini_model: "gemini-2.5-pro".to_string(),
            youtube_api_key: "test-yt-key".to_string(),
            youtube_credentials_path: "data/credentials/custom.json".to_string(),
            youtube_client_id: "test-client-id".to_string(),
            youtube_client_secret: "test-client-secret".to_string(),
            youtube_refresh_token: "test-refresh".to_string(),
            youtube_access_token: "test-access".to_string(),
            youtube_channel_name: "Rust VN".to_string(),
            default_privacy: VideoPrivacy::Unlisted,
            output_dir: "custom_out".to_string(),
            ffmpeg_path: "C:/ffmpeg/bin/ffmpeg.exe".to_string(),
            tts_engine: TtsEngine::CitVoiceStudio,
            cit_voice_url: "http://127.0.0.1:8001".to_string(),
            tts_speed: 1.15,
            tts_voice: "Hải Đăng".to_string(),
            dry_run: false,
            redis_enabled: true,
            redis_url: "redis://127.0.0.1:6379".to_string(),
            redis_password: "test-redis-secret".to_string(),
            minimize_to_tray: false,
            ..AppSettings::default()
        };
        storage
            .save_settings(&settings)
            .expect("save_settings should succeed");
        assert!(storage.db_path().exists());
        let loaded_settings = storage
            .load_settings()
            .expect("load_settings should succeed");
        assert_eq!(loaded_settings, settings);

        // 2. Plans + episodes roundtrip
        let ep1 = Episode {
            id: "ep-1".to_string(),
            index: 1,
            title: "Tập 1: Giới thiệu".to_string(),
            description: "Mô tả tập 1".to_string(),
            tags: vec!["rust".to_string(), "tutorial".to_string()],
            content_outline: "Dàn ý 1".to_string(),
            narration_script: "Lời thoại 1".to_string(),
            slides: Vec::new(),
            target_duration_mins: 4.5,
            scheduled_date: "2026-12-06".to_string(),
            scheduled_time: "20:00".to_string(),
            status: EpisodeStatus::Published,
            video_path: Some("output/ep1.mp4".to_string()),
            thumbnail_path: Some("output/ep1_thumbnail.png".to_string()),
            youtube_video_id: Some("vid-1".to_string()),
            youtube_url: Some("https://youtu.be/vid-1".to_string()),
            published_at: Some("2026-12-06T09:00:00+07:00".to_string()),
            error_message: None,
            ..Episode::default()
        };
        let ep2 = Episode {
            id: "ep-2".to_string(),
            index: 2,
            title: "Tập 2: Ownership".to_string(),
            description: "Mô tả tập 2".to_string(),
            tags: vec!["ownership".to_string()],
            content_outline: "Dàn ý 2".to_string(),
            narration_script: String::new(),
            slides: Vec::new(),
            target_duration_mins: 5.0,
            scheduled_date: "2026-12-07".to_string(),
            scheduled_time: "18:30".to_string(),
            status: EpisodeStatus::Failed,
            video_path: None,
            thumbnail_path: None,
            youtube_video_id: None,
            youtube_url: None,
            published_at: None,
            error_message: Some("Transient error".to_string()),
            ..Episode::default()
        };

        let plan = SeriesPlan {
            id: "plan-rust".to_string(),
            name: "Học Rust".to_string(),
            request: PlanRequest {
                topic: "Rust từ A-Z".to_string(),
                min_episodes: 30,
                min_duration_mins: 3,
                max_duration_mins: 6,
                episodes_per_day: 2,
                start_date: "2026-12-06".to_string(),
                default_publish_time: "20:00".to_string(),
                language: "Tiếng Việt".to_string(),
                extra_instructions: "Dễ hiểu".to_string(),
            },
            created_at: "2026-12-06T08:00:00+07:00".to_string(),
            episodes: vec![ep1, ep2],
            is_active: true,
            youtube_playlist_id: Some("PL_RUST_01".to_string()),
        };

        let plans_after_upsert = storage
            .upsert_plan(&plan)
            .expect("upsert_plan should succeed");
        assert_eq!(plans_after_upsert, vec![plan.clone()]);

        // 3. Delete plan and verify ON DELETE CASCADE clears episodes table
        let plans_after_delete = storage
            .delete_plan("plan-rust")
            .expect("delete_plan should succeed");
        assert!(plans_after_delete.is_empty());

        let conn = Connection::open(storage.db_path()).expect("db should open");
        let orphan_episodes: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM episodes WHERE plan_id = 'plan-rust'",
                [],
                |row| row.get(0),
            )
            .expect("episode count query should succeed");
        assert_eq!(orphan_episodes, 0);

        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn sqlite_auto_migrates_legacy_json_files_once() {
        let temp_dir = std::env::temp_dir().join(format!("ays-sqlite-mig-{}", Uuid::new_v4()));
        fs::create_dir_all(&temp_dir).expect("temp_dir should be created");

        let legacy_settings = AppSettings {
            gemini_api_key: "legacy-key".to_string(),
            gemini_model: "gemini-2.5-flash".to_string(),
            youtube_credentials_path: String::new(),
            dry_run: false,
            ..AppSettings::default()
        };
        let legacy_plans = vec![SeriesPlan {
            id: "legacy-plan-1".to_string(),
            name: "Legacy Series".to_string(),
            episodes: vec![Episode {
                id: "legacy-ep-1".to_string(),
                index: 1,
                title: "Legacy Ep 1".to_string(),
                scheduled_date: "2026-12-06".to_string(),
                ..Episode::default()
            }],
            ..SeriesPlan::default()
        }];
        let legacy_models = GeminiModelCache {
            models: vec![GeminiModelInfo {
                id: "gemini-2.5-flash".to_string(),
                display_name: "Gemini 2.5 Flash".to_string(),
                description: "Legacy cached model".to_string(),
            }],
            fetched_at: "2026-12-05 18:00:00".to_string(),
        };
        let legacy_skills = vec![AiSkill {
            id: "legacy-skill-1".to_string(),
            name: "Legacy Hook Skill".to_string(),
            description: "Migrated skill".to_string(),
            content: "Hook in 10 seconds.".to_string(),
            source_url: None,
            scope: SkillScope::Both,
            enabled: true,
            updated_at: "2026-12-05 18:00:00".to_string(),
            ..AiSkill::default()
        }];

        fs::write(
            temp_dir.join(SETTINGS_FILE),
            serde_json::to_string_pretty(&legacy_settings).unwrap(),
        )
        .unwrap();
        fs::write(
            temp_dir.join(PLANS_FILE),
            serde_json::to_string_pretty(&legacy_plans).unwrap(),
        )
        .unwrap();
        fs::write(
            temp_dir.join(GEMINI_MODELS_FILE),
            serde_json::to_string_pretty(&legacy_models).unwrap(),
        )
        .unwrap();
        fs::write(
            temp_dir.join(SKILLS_FILE),
            serde_json::to_string_pretty(&legacy_skills).unwrap(),
        )
        .unwrap();

        let storage = Storage::with_dir(&temp_dir);
        assert_eq!(storage.load_settings().unwrap(), legacy_settings);
        assert_eq!(storage.load_plans().unwrap(), legacy_plans);
        assert_eq!(storage.load_gemini_models(), legacy_models);
        let loaded_skills = storage.load_skills();
        assert!(loaded_skills.contains(&legacy_skills[0]));
        assert!(loaded_skills
            .iter()
            .any(|s| s.id == DEFAULT_REMOTION_SKILL_ID && s.enabled));

        // Deleting migrated rows must NOT resurrect them from legacy JSON on subsequent opens.
        storage.delete_plan("legacy-plan-1").unwrap();
        storage.delete_skill("legacy-skill-1").unwrap();
        storage.delete_skill(DEFAULT_REMOTION_SKILL_ID).unwrap();
        storage.delete_skill(DEFAULT_VERTICAL_REMOTION_SKILL_ID).unwrap();
        let storage_reopened = Storage::with_dir(&temp_dir);
        assert!(storage_reopened.load_plans().unwrap().is_empty());
        assert!(storage_reopened.load_skills().is_empty());

        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn sqlite_seeds_default_remotion_skill_once_and_respects_user_delete() {
        let temp_dir =
            std::env::temp_dir().join(format!("ays-sqlite-remotion-skill-{}", Uuid::new_v4()));
        let storage = Storage::with_dir(&temp_dir);

        let skills = storage.load_skills();
        let seeded = skills
            .iter()
            .find(|s| s.id == DEFAULT_REMOTION_SKILL_ID)
            .expect("default Remotion 16:9 skill should be seeded automatically");
        assert!(seeded.enabled);
        assert_eq!(seeded.scope, SkillScope::Both);
        assert_eq!(
            seeded.source_url.as_deref(),
            Some(DEFAULT_REMOTION_SKILL_URL)
        );
        assert!(seeded.content.contains("1920x1080"));

        // If the user edits or deletes the seeded skill, reopening must NOT overwrite or recreate it.
        storage
            .delete_skill(DEFAULT_REMOTION_SKILL_ID)
            .expect("delete_skill should succeed");
        let reopened = Storage::with_dir(&temp_dir);
        assert!(
            reopened
                .load_skills()
                .iter()
                .all(|s| s.id != DEFAULT_REMOTION_SKILL_ID),
            "deleted default Remotion skill must not be re-seeded"
        );

        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn sqlite_upgrades_v3_default_remotion_skill_to_v4_once_and_preserves_enabled_and_custom_skills()
    {
        let temp_dir =
            std::env::temp_dir().join(format!("ays-sqlite-remotion-skill-v4-{}", Uuid::new_v4()));
        let storage = Storage::with_dir(&temp_dir);

        // Simulate an existing v3 database: old v3 default skill row (with user enabled=false)
        // + custom user skill + only v1/v2/v3 meta keys (no v4 meta key).
        {
            let conn = storage.open_db().expect("open_db should succeed");
            conn.execute(
                "DELETE FROM app_meta WHERE key = ?1",
                params![META_SEEDED_DEFAULT_REMOTION_SKILL_V4],
            )
            .expect("delete v4 meta key");
            conn.execute(
                "UPDATE ai_skills
                 SET name = 'Old v3 Name', description = 'Old v3 Desc', content = 'Old v3 Content', enabled = 0
                 WHERE id = ?1",
                params![DEFAULT_REMOTION_SKILL_ID],
            )
            .expect("downgrade default skill to v3 with enabled=0");
        }

        let custom_skill = AiSkill {
            id: "user-custom-skill".to_string(),
            name: "My Custom Hook Skill".to_string(),
            description: "Keep me untouched".to_string(),
            content: "Custom prompt rules".to_string(),
            source_url: None,
            scope: SkillScope::Scripting,
            enabled: true,
            updated_at: "2026-01-01 00:00:00".to_string(),
            ..AiSkill::default()
        };
        storage
            .upsert_skill(custom_skill)
            .expect("upsert custom skill should succeed");

        // Reopen DB: v4 migration should upgrade the default skill in-place, preserve enabled=false,
        // and leave custom user skill intact.
        let reopened = Storage::with_dir(&temp_dir);
        let skills = reopened.load_skills();
        let upgraded = skills
            .iter()
            .find(|s| s.id == DEFAULT_REMOTION_SKILL_ID)
            .expect("default skill should exist after v4 upgrade");
        assert!(!upgraded.enabled, "v4 migration must preserve user enabled toggle");
        assert!(upgraded.content.contains("Sentence-Synced Kinetic"));
        assert!(upgraded.content.contains("3–7 giây/scene"));
        assert!(upgraded.content.contains("30–55 micro-scenes"));
        assert!(upgraded.content.contains("80–140 micro-scenes"));
        assert!(upgraded.content.contains("strokeDashoffset"));
        assert!(upgraded.content.contains("subtitles[].startSecs"));
        assert!(upgraded.content.contains("slide_timings[]"));
        assert!(upgraded.content.contains("JetBrains Mono"));
        assert!(upgraded.content.contains("-18dB"));
        assert!(upgraded.description.contains("Dark Engineering Whiteboard"));
        assert!(upgraded.description.contains("3–7 giây/scene"));
        assert_eq!(upgraded.name, "Remotion 16:9 Tech-Explainer Studio");

        let preserved_custom = skills
            .iter()
            .find(|s| s.id == "user-custom-skill")
            .expect("custom user skill should remain untouched");
        assert_eq!(preserved_custom.content, "Custom prompt rules");
        assert_eq!(preserved_custom.description, "Keep me untouched");

        // Subsequent user edit to the v4 default skill must NOT be overwritten on next open.
        let mut user_edited = upgraded.clone();
        user_edited.content = "User customized v4 content".to_string();
        reopened
            .upsert_skill(user_edited)
            .expect("user edit should succeed");

        let reopened_again = Storage::with_dir(&temp_dir);
        let after_edit = reopened_again
            .load_skills()
            .into_iter()
            .find(|s| s.id == DEFAULT_REMOTION_SKILL_ID)
            .expect("edited default skill should persist");
        assert_eq!(after_edit.content, "User customized v4 content");

        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn sqlite_migrates_legacy_db_missing_publish_time_columns() {
        let temp_dir = std::env::temp_dir().join(format!("ays-sqlite-col-mig-{}", Uuid::new_v4()));
        fs::create_dir_all(&temp_dir).expect("temp_dir should be created");
        let storage = Storage::with_dir(&temp_dir);

        // Create a legacy SQLite DB without default_publish_time or scheduled_time columns.
        {
            let conn = Connection::open(storage.db_path()).expect("legacy db should open");
            conn.execute_batch(
                "CREATE TABLE series_plans (
                    id TEXT PRIMARY KEY,
                    name TEXT NOT NULL,
                    created_at TEXT NOT NULL,
                    is_active INTEGER NOT NULL,
                    topic TEXT NOT NULL,
                    min_episodes INTEGER NOT NULL,
                    min_duration_mins INTEGER NOT NULL,
                    max_duration_mins INTEGER NOT NULL,
                    episodes_per_day INTEGER NOT NULL,
                    language TEXT NOT NULL,
                    extra_instructions TEXT NOT NULL,
                    sort_order INTEGER NOT NULL DEFAULT 0
                );
                CREATE TABLE episodes (
                    id TEXT PRIMARY KEY,
                    plan_id TEXT NOT NULL REFERENCES series_plans(id) ON DELETE CASCADE,
                    idx INTEGER NOT NULL,
                    title TEXT NOT NULL,
                    description TEXT NOT NULL,
                    tags_json TEXT NOT NULL,
                    content_outline TEXT NOT NULL,
                    narration_script TEXT NOT NULL,
                    target_duration_mins REAL NOT NULL,
                    scheduled_date TEXT NOT NULL,
                    status TEXT NOT NULL,
                    video_path TEXT,
                    youtube_video_id TEXT,
                    youtube_url TEXT,
                    published_at TEXT,
                    error_message TEXT
                );
                INSERT INTO series_plans (
                    id, name, created_at, is_active, topic, min_episodes,
                    min_duration_mins, max_duration_mins, episodes_per_day,
                    language, extra_instructions, sort_order
                ) VALUES (
                    'legacy-p1', 'Legacy Plan', '2026-12-01T10:00:00Z', 1, 'Rust',
                    10, 3, 5, 1, 'Vietnamese', '', 0
                );
                INSERT INTO episodes (
                    id, plan_id, idx, title, description, tags_json,
                    content_outline, narration_script, target_duration_mins,
                    scheduled_date, status
                ) VALUES (
                    'legacy-e1', 'legacy-p1', 1, 'Episode 1', 'Desc', '[]',
                    'Outline', '', 4.0, '2026-12-07', 'Planned'
                );",
            )
            .expect("legacy schema + seed should succeed");
        }

        // Opening via Storage must safely ALTER TABLE and load existing rows with '19:00' default.
        let mut loaded = storage
            .load_plans()
            .expect("load_plans should migrate legacy DB cleanly");
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].request.default_publish_time, "19:00");
        assert_eq!(loaded[0].episodes.len(), 1);
        assert_eq!(loaded[0].episodes[0].scheduled_time, "19:00");

        // Updating and saving custom publish times must persist cleanly.
        loaded[0].request.default_publish_time = "20:30".to_string();
        loaded[0].episodes[0].scheduled_time = "07:00".to_string();
        storage
            .upsert_plan(&loaded[0])
            .expect("upsert_plan after migration should succeed");

        let reloaded = storage.load_plans().expect("reloaded plans should succeed");
        assert_eq!(reloaded[0].request.default_publish_time, "20:30");
        assert_eq!(reloaded[0].episodes[0].scheduled_time, "07:00");

        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn sqlite_roundtrip_preserves_video_ready_status() {
        let temp_dir = std::env::temp_dir().join(format!("ays-sqlite-vr-{}", Uuid::new_v4()));
        let storage = Storage::with_dir(&temp_dir);

        let plan = SeriesPlan {
            id: "plan-vr".to_string(),
            name: "Video Ready Plan".to_string(),
            episodes: vec![Episode {
                id: "ep-vr-1".to_string(),
                index: 1,
                title: "Pre-rendered Episode".to_string(),
                status: EpisodeStatus::VideoReady,
                video_path: Some("output/plan-vr/ep01.mp4".to_string()),
                ..Episode::default()
            }],
            ..SeriesPlan::default()
        };

        storage
            .upsert_plan(&plan)
            .expect("upsert_plan should succeed");
        let reloaded = storage.load_plans().expect("load_plans should succeed");
        assert_eq!(reloaded.len(), 1);
        assert_eq!(reloaded[0].episodes[0].status, EpisodeStatus::VideoReady);
        assert_eq!(
            reloaded[0].episodes[0].video_path.as_deref(),
            Some("output/plan-vr/ep01.mp4")
        );

        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn sqlite_migrates_legacy_app_settings_missing_tts_columns() {
        let temp_dir = std::env::temp_dir().join(format!("ays-sqlite-tts-mig-{}", Uuid::new_v4()));
        fs::create_dir_all(&temp_dir).expect("temp_dir should be created");
        let storage = Storage::with_dir(&temp_dir);

        // Create a legacy app_settings table without tts_engine, cit_voice_url, or tts_speed.
        {
            let conn = Connection::open(storage.db_path()).expect("legacy db should open");
            conn.execute_batch(
                "CREATE TABLE app_settings (
                    id INTEGER PRIMARY KEY CHECK (id = 1),
                    gemini_api_key TEXT NOT NULL,
                    gemini_model TEXT NOT NULL,
                    youtube_api_key TEXT NOT NULL,
                    youtube_credentials_path TEXT NOT NULL,
                    youtube_client_id TEXT NOT NULL,
                    youtube_client_secret TEXT NOT NULL,
                    youtube_refresh_token TEXT NOT NULL,
                    youtube_access_token TEXT NOT NULL,
                    youtube_channel_name TEXT NOT NULL,
                    default_privacy TEXT NOT NULL,
                    output_dir TEXT NOT NULL,
                    ffmpeg_path TEXT NOT NULL,
                    tts_voice TEXT NOT NULL,
                    dry_run INTEGER NOT NULL
                );
                INSERT INTO app_settings (
                    id, gemini_api_key, gemini_model, youtube_api_key,
                    youtube_credentials_path, youtube_client_id, youtube_client_secret,
                    youtube_refresh_token, youtube_access_token, youtube_channel_name,
                    default_privacy, output_dir, ffmpeg_path, tts_voice, dry_run
                ) VALUES (
                    1, 'test-key', 'gemini-2.5-flash', '',
                    'data/credentials/yt-v3.json', '', '',
                    '', '', 'My Channel',
                    'private', 'output', 'ffmpeg', 'vi-VN-HoaiMyNeural', 1
                );",
            )
            .expect("legacy app_settings schema + seed should succeed");
        }

        // Opening via Storage must safely ALTER TABLE and return sensible defaults for new TTS fields.
        let mut loaded = storage
            .load_settings()
            .expect("load_settings should migrate legacy app_settings cleanly");
        assert_eq!(loaded.gemini_api_key, "test-key");
        assert_eq!(loaded.tts_engine, TtsEngine::CitVoiceStudio);
        assert_eq!(loaded.cit_voice_url, crate::models::DEFAULT_CIT_VOICE_URL);
        assert!((loaded.tts_speed - 1.0).abs() < 0.001);
        assert_eq!(loaded.tts_voice, "vi-VN-HoaiMyNeural");

        // Legacy "WindowsSapi" rows written in SQLite must normalize smoothly to CitVoiceStudio.
        {
            let conn = Connection::open(storage.db_path()).expect("db should open");
            conn.execute(
                "UPDATE app_settings SET tts_engine = 'WindowsSapi' WHERE id = 1",
                [],
            )
            .expect("legacy tts_engine update should succeed");
        }
        let normalized = storage
            .load_settings()
            .expect("load_settings should normalize legacy WindowsSapi row");
        assert_eq!(normalized.tts_engine, TtsEngine::CitVoiceStudio);

        // Updating and saving custom TTS settings must persist cleanly.
        loaded.tts_engine = TtsEngine::CitVoiceStudio;
        loaded.cit_voice_url = "http://127.0.0.1:9001".to_string();
        loaded.tts_speed = 1.25;
        loaded.tts_voice = "Mai Anh".to_string();
        storage
            .save_settings(&loaded)
            .expect("save_settings after migration should succeed");

        let reloaded = storage
            .load_settings()
            .expect("reloaded settings should succeed");
        assert_eq!(reloaded.tts_engine, TtsEngine::CitVoiceStudio);
        assert_eq!(reloaded.cit_voice_url, "http://127.0.0.1:9001");
        assert!((reloaded.tts_speed - 1.25).abs() < 0.001);
        assert_eq!(reloaded.tts_voice, "Mai Anh");

        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn sqlite_migrates_legacy_app_settings_missing_gemini_cli_columns() {
        let temp_dir =
            std::env::temp_dir().join(format!("ays-sqlite-gemini-cli-mig-{}", Uuid::new_v4()));
        fs::create_dir_all(&temp_dir).expect("temp_dir should be created");
        let storage = Storage::with_dir(&temp_dir);

        // Create a legacy app_settings table without gemini_backend or gemini_cli_path.
        {
            let conn = Connection::open(storage.db_path()).expect("legacy db should open");
            conn.execute_batch(
                "CREATE TABLE app_settings (
                    id INTEGER PRIMARY KEY CHECK (id = 1),
                    gemini_api_key TEXT NOT NULL,
                    gemini_model TEXT NOT NULL,
                    youtube_api_key TEXT NOT NULL,
                    youtube_credentials_path TEXT NOT NULL,
                    youtube_client_id TEXT NOT NULL,
                    youtube_client_secret TEXT NOT NULL,
                    youtube_refresh_token TEXT NOT NULL,
                    youtube_access_token TEXT NOT NULL,
                    youtube_channel_name TEXT NOT NULL,
                    default_privacy TEXT NOT NULL,
                    output_dir TEXT NOT NULL,
                    ffmpeg_path TEXT NOT NULL,
                    tts_engine TEXT NOT NULL DEFAULT 'cit_voice_studio',
                    cit_voice_url TEXT NOT NULL DEFAULT 'http://127.0.0.1:8001',
                    tts_speed REAL NOT NULL DEFAULT 1.0,
                    tts_voice TEXT NOT NULL,
                    dry_run INTEGER NOT NULL
                );
                INSERT INTO app_settings (
                    id, gemini_api_key, gemini_model, youtube_api_key,
                    youtube_credentials_path, youtube_client_id, youtube_client_secret,
                    youtube_refresh_token, youtube_access_token, youtube_channel_name,
                    default_privacy, output_dir, ffmpeg_path,
                    tts_engine, cit_voice_url, tts_speed, tts_voice, dry_run
                ) VALUES (
                    1, 'legacy-api-key', 'gemini-2.5-flash', '',
                    '', '', '',
                    '', '', 'Channel',
                    'private', 'output', 'ffmpeg',
                    'cit_voice_studio', 'http://127.0.0.1:8001', 1.0, 'Hải Đăng', 1
                );",
            )
            .expect("legacy app_settings schema + seed should succeed");
        }

        // Opening via Storage must safely ALTER TABLE and default to ApiKey + "agy" + default prompts.
        let mut loaded = storage
            .load_settings()
            .expect("load_settings should migrate legacy app_settings cleanly");
        assert_eq!(loaded.gemini_api_key, "legacy-api-key");
        assert_eq!(loaded.gemini_backend, GeminiBackend::Cli);
        assert_eq!(loaded.gemini_cli_path, "agy");
        assert!(loaded.cli_enable_video_pass);
        assert!(!loaded.cli_system_prompt_metadata.trim().is_empty());
        assert!(!loaded.cli_system_prompt_video.trim().is_empty());

        // Switching to CLI and saving custom path must persist cleanly.
        loaded.gemini_backend = GeminiBackend::Cli;
        loaded.gemini_cli_path = r"C:\Users\DevT\bin\agy.cmd".to_string();
        loaded.cli_enable_video_pass = false;
        storage
            .save_settings(&loaded)
            .expect("save_settings after migration should succeed");

        let reloaded = storage
            .load_settings()
            .expect("reloaded settings should succeed");
        assert_eq!(reloaded.gemini_backend, GeminiBackend::Cli);
        assert_eq!(reloaded.gemini_cli_path, r"C:\Users\DevT\bin\agy.cmd");
        assert!(!reloaded.cli_enable_video_pass);

        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn sqlite_storage_migrates_untouched_gemini_cli_path_to_agy_once() {
        let temp_dir = std::env::temp_dir().join(format!("ays-mig-agy-{}", Uuid::new_v4()));
        let storage = Storage::with_dir(&temp_dir);
        fs::create_dir_all(&temp_dir).expect("create temp dir");

        // Simulate an existing DB that already had gemini_cli_path = 'gemini' before agy migration.
        {
            let conn = Connection::open(storage.db_path()).expect("open raw sqlite");
            conn.execute_batch(
                "CREATE TABLE app_settings (
                    id INTEGER PRIMARY KEY CHECK (id = 1),
                    gemini_backend TEXT NOT NULL DEFAULT 'Cli',
                    gemini_cli_path TEXT NOT NULL DEFAULT 'gemini',
                    gemini_api_key TEXT NOT NULL,
                    gemini_model TEXT NOT NULL,
                    youtube_api_key TEXT NOT NULL,
                    youtube_credentials_path TEXT NOT NULL,
                    youtube_client_id TEXT NOT NULL,
                    youtube_client_secret TEXT NOT NULL,
                    youtube_refresh_token TEXT NOT NULL,
                    youtube_access_token TEXT NOT NULL,
                    youtube_channel_name TEXT NOT NULL,
                    default_privacy TEXT NOT NULL,
                    output_dir TEXT NOT NULL,
                    ffmpeg_path TEXT NOT NULL,
                    tts_engine TEXT NOT NULL DEFAULT 'cit_voice_studio',
                    cit_voice_url TEXT NOT NULL DEFAULT 'http://127.0.0.1:8001',
                    tts_speed REAL NOT NULL DEFAULT 1.0,
                    tts_voice TEXT NOT NULL,
                    dry_run INTEGER NOT NULL
                );
                INSERT INTO app_settings VALUES (
                    1, 'Cli', 'gemini', '', '', '', '', '', '', '', '', 'Ch',
                    'private', 'output', 'ffmpeg', 'cit_voice_studio',
                    'http://127.0.0.1:8001', 1.0, 'Hải Đăng', 1
                );",
            )
            .expect("seed old gemini cli row");
        }

        let loaded = storage.load_settings().expect("load migrated settings");
        assert_eq!(loaded.gemini_cli_path, "agy");
        assert!(loaded.cli_enable_video_pass);
        assert!(!loaded.cli_system_prompt_metadata.trim().is_empty());
        assert!(!loaded.cli_system_prompt_video.trim().is_empty());

        // If the user explicitly sets 'gemini' again AFTER migration ran, it must NOT be overwritten.
        let mut custom = loaded.clone();
        custom.gemini_cli_path = "gemini".to_string();
        storage
            .save_settings(&custom)
            .expect("save custom cli path");
        let reloaded = storage.load_settings().expect("reload after explicit save");
        assert_eq!(reloaded.gemini_cli_path, "gemini");

        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn sqlite_migrates_legacy_episodes_missing_slides_json_and_roundtrips_slides() {
        let temp_dir =
            std::env::temp_dir().join(format!("ays-sqlite-slides-mig-{}", Uuid::new_v4()));
        fs::create_dir_all(&temp_dir).expect("temp_dir should be created");
        let storage = Storage::with_dir(&temp_dir);

        // Create legacy series_plans + episodes tables without slides_json column.
        {
            let conn = Connection::open(storage.db_path()).expect("open legacy sqlite db");
            conn.execute_batch(
                "CREATE TABLE series_plans (
                    id TEXT PRIMARY KEY,
                    name TEXT NOT NULL,
                    created_at TEXT NOT NULL,
                    is_active INTEGER NOT NULL,
                    topic TEXT NOT NULL,
                    min_episodes INTEGER NOT NULL,
                    min_duration_mins INTEGER NOT NULL,
                    max_duration_mins INTEGER NOT NULL,
                    episodes_per_day INTEGER NOT NULL,
                    default_publish_time TEXT NOT NULL DEFAULT '19:00',
                    language TEXT NOT NULL,
                    extra_instructions TEXT NOT NULL,
                    sort_order INTEGER NOT NULL DEFAULT 0
                );
                CREATE TABLE episodes (
                    id TEXT PRIMARY KEY,
                    plan_id TEXT NOT NULL REFERENCES series_plans(id) ON DELETE CASCADE,
                    idx INTEGER NOT NULL,
                    title TEXT NOT NULL,
                    description TEXT NOT NULL,
                    tags_json TEXT NOT NULL,
                    content_outline TEXT NOT NULL,
                    narration_script TEXT NOT NULL,
                    target_duration_mins REAL NOT NULL,
                    scheduled_date TEXT NOT NULL,
                    scheduled_time TEXT NOT NULL DEFAULT '19:00',
                    status TEXT NOT NULL,
                    video_path TEXT,
                    youtube_video_id TEXT,
                    youtube_url TEXT,
                    published_at TEXT,
                    error_message TEXT
                );
                INSERT INTO series_plans (
                    id, name, created_at, is_active, topic, min_episodes,
                    min_duration_mins, max_duration_mins, episodes_per_day,
                    default_publish_time, language, extra_instructions, sort_order
                ) VALUES (
                    'plan-legacy', 'Legacy Series', '2026-12-01T00:00:00+07:00', 1, 'Rust', 1,
                    3, 5, 1, '19:00', 'Tiếng Việt', '', 0
                );
                INSERT INTO episodes (
                    id, plan_id, idx, title, description, tags_json,
                    content_outline, narration_script, target_duration_mins,
                    scheduled_date, scheduled_time, status
                ) VALUES (
                    'ep-legacy', 'plan-legacy', 1, 'Tập 1', 'Mô tả', '[\"rust\"]',
                    '- Hook\n- Core', 'Lời thoại sẵn có', 4.0,
                    '2026-12-01', '19:00', 'Planned'
                );",
            )
            .expect("seed legacy episodes table");
        }

        // Loading via Storage must safely ALTER TABLE episodes ADD COLUMN slides_json and return empty slides.
        let mut plans = storage
            .load_plans()
            .expect("load_plans should migrate legacy episodes cleanly");
        assert_eq!(plans.len(), 1);
        assert_eq!(plans[0].episodes.len(), 1);
        assert!(plans[0].episodes[0].slides.is_empty());
        assert!(plans[0].episodes[0].has_generated_content());

        // Saving custom slides must persist and roundtrip cleanly.
        let expected_slides = vec![
            SlideSpec {
                heading: "Slide 1: Hook".to_string(),
                bullets: vec!["Ý 1".to_string(), "Ý 2".to_string()],
                code_snippet: None,
                narration: "Lời thoại mở đầu cho slide 1.".to_string(),
                tts_narration: "Lời thoại mở đầu, cho slide một.".to_string(),
            },
            SlideSpec {
                heading: "Slide 2: Code".to_string(),
                bullets: vec!["Ownership".to_string()],
                code_snippet: Some("fn main() { println!(\"Hi\"); }".to_string()),
                narration: "Lời thoại giải thích code cho slide 2.".to_string(),
                tts_narration: "Lời thoại giải thích cốt cho slide hai.".to_string(),
            },
        ];
        plans[0].episodes[0].slides = expected_slides.clone();
        storage
            .upsert_plan(&plans[0])
            .expect("upsert_plan with slides should succeed");

        let reloaded = storage
            .load_plans()
            .expect("reload_plans after saving slides should succeed");
        assert_eq!(reloaded[0].episodes[0].slides, expected_slides);

        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn sqlite_migrates_legacy_episodes_missing_thumbnail_path_and_roundtrips() {
        let temp_dir =
            std::env::temp_dir().join(format!("ays-sqlite-thumb-mig-{}", Uuid::new_v4()));
        fs::create_dir_all(&temp_dir).expect("temp_dir should be created");
        let storage = Storage::with_dir(&temp_dir);

        // Create legacy series_plans + episodes tables without thumbnail_path column.
        {
            let conn = Connection::open(storage.db_path()).expect("legacy db should open");
            conn.execute_batch(
                r#"
                CREATE TABLE series_plans (
                    id TEXT PRIMARY KEY,
                    name TEXT NOT NULL,
                    created_at TEXT NOT NULL,
                    is_active INTEGER NOT NULL,
                    topic TEXT NOT NULL,
                    min_episodes INTEGER NOT NULL,
                    min_duration_mins INTEGER NOT NULL,
                    max_duration_mins INTEGER NOT NULL,
                    episodes_per_day INTEGER NOT NULL,
                    default_publish_time TEXT NOT NULL DEFAULT '19:00',
                    language TEXT NOT NULL,
                    extra_instructions TEXT NOT NULL,
                    sort_order INTEGER NOT NULL DEFAULT 0
                );
                CREATE TABLE episodes (
                    id TEXT PRIMARY KEY,
                    plan_id TEXT NOT NULL,
                    idx INTEGER NOT NULL,
                    title TEXT NOT NULL,
                    description TEXT NOT NULL,
                    tags_json TEXT NOT NULL,
                    content_outline TEXT NOT NULL,
                    narration_script TEXT NOT NULL,
                    slides_json TEXT NOT NULL DEFAULT '[]',
                    target_duration_mins REAL NOT NULL,
                    scheduled_date TEXT NOT NULL,
                    scheduled_time TEXT NOT NULL DEFAULT '19:00',
                    status TEXT NOT NULL,
                    video_path TEXT,
                    youtube_video_id TEXT,
                    youtube_url TEXT,
                    published_at TEXT,
                    error_message TEXT
                );
                INSERT INTO series_plans (
                    id, name, created_at, is_active, topic, min_episodes,
                    min_duration_mins, max_duration_mins, episodes_per_day,
                    default_publish_time, language, extra_instructions, sort_order
                ) VALUES (
                    'plan-thumb', 'Thumb Series', '2026-12-09T00:00:00Z', 1, 'Rust', 10,
                    3, 5, 1, '19:00', 'Vietnamese', '', 0
                );
                INSERT INTO episodes (
                    id, plan_id, idx, title, description, tags_json, content_outline,
                    narration_script, slides_json, target_duration_mins, scheduled_date,
                    scheduled_time, status, video_path, youtube_video_id, youtube_url,
                    published_at, error_message
                ) VALUES (
                    'ep-thumb-1', 'plan-thumb', 1, 'Ep 1', 'Desc', '["rust"]', 'Outline',
                    'Script', '[]', 4.0, '2026-12-09', '19:00', 'VideoReady',
                    'output/plan-thumb/ep_01.mp4', NULL, NULL, NULL, NULL
                );
                "#,
            )
            .expect("legacy episodes table should be created");
        }

        let mut plans = storage
            .load_plans()
            .expect("load_plans should migrate missing thumbnail_path cleanly");
        assert_eq!(plans.len(), 1);
        assert_eq!(plans[0].episodes[0].thumbnail_path, None);

        plans[0].episodes[0].thumbnail_path =
            Some("output/plan-thumb/ep_01_thumbnail.png".to_string());
        storage
            .upsert_plan(&plans[0])
            .expect("upsert_plan with thumbnail_path should succeed");

        let reloaded = storage
            .load_plans()
            .expect("reload_plans after saving thumbnail_path should succeed");
        assert_eq!(
            reloaded[0].episodes[0].thumbnail_path.as_deref(),
            Some("output/plan-thumb/ep_01_thumbnail.png")
        );

        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn sqlite_migrates_legacy_settings_missing_redis_and_tray_columns_and_roundtrips() {
        let temp_dir =
            std::env::temp_dir().join(format!("ays-sqlite-redis-mig-{}", Uuid::new_v4()));
        fs::create_dir_all(&temp_dir).expect("temp_dir should be created");
        let storage = Storage::with_dir(&temp_dir);

        {
            let conn = Connection::open(storage.db_path()).expect("legacy db should open");
            conn.execute_batch(
                r#"
                CREATE TABLE app_settings (
                    id INTEGER PRIMARY KEY CHECK (id = 1),
                    gemini_backend TEXT NOT NULL DEFAULT 'ApiKey',
                    gemini_cli_path TEXT NOT NULL DEFAULT 'agy',
                    cli_system_prompt_metadata TEXT NOT NULL DEFAULT '',
                    cli_enable_video_pass INTEGER NOT NULL DEFAULT 1,
                    cli_system_prompt_video TEXT NOT NULL DEFAULT '',
                    gemini_api_key TEXT NOT NULL,
                    gemini_model TEXT NOT NULL,
                    youtube_api_key TEXT NOT NULL,
                    youtube_credentials_path TEXT NOT NULL,
                    youtube_client_id TEXT NOT NULL,
                    youtube_client_secret TEXT NOT NULL,
                    youtube_refresh_token TEXT NOT NULL,
                    youtube_access_token TEXT NOT NULL,
                    youtube_channel_name TEXT NOT NULL,
                    default_privacy TEXT NOT NULL,
                    output_dir TEXT NOT NULL,
                    ffmpeg_path TEXT NOT NULL,
                    tts_engine TEXT NOT NULL DEFAULT 'cit_voice_studio',
                    cit_voice_url TEXT NOT NULL DEFAULT 'http://127.0.0.1:8001',
                    tts_speed REAL NOT NULL DEFAULT 1.0,
                    tts_voice TEXT NOT NULL,
                    dry_run INTEGER NOT NULL
                );
                INSERT INTO app_settings (
                    id, gemini_api_key, gemini_model, youtube_api_key,
                    youtube_credentials_path, youtube_client_id, youtube_client_secret,
                    youtube_refresh_token, youtube_access_token, youtube_channel_name,
                    default_privacy, output_dir, ffmpeg_path, tts_voice, dry_run
                ) VALUES (
                    1, '', 'gemini-2.5-flash', '', '', '', '', '', '', '',
                    'private', 'output', 'ffmpeg', 'Hải Đăng', 1
                );
                "#,
            )
            .expect("legacy app_settings table should be created");
        }

        let mut settings = storage
            .load_settings()
            .expect("load_settings should migrate missing redis/tray columns cleanly");
        assert!(settings.redis_enabled);
        assert_eq!(settings.redis_url, "redis://127.0.0.1:6379");
        assert_eq!(settings.redis_password, "");
        assert!(settings.minimize_to_tray);

        settings.redis_enabled = false;
        settings.redis_url = "redis://127.0.0.1:6380/2".to_string();
        settings.redis_password = "sample-test-token".to_string();
        settings.minimize_to_tray = false;

        storage
            .save_settings(&settings)
            .expect("save_settings with redis/tray fields should succeed");

        let reloaded = storage
            .load_settings()
            .expect("reload settings after saving redis/tray fields should succeed");
        assert!(!reloaded.redis_enabled);
        assert_eq!(reloaded.redis_url, "redis://127.0.0.1:6380/2");
        assert_eq!(reloaded.redis_password, "sample-test-token");
        assert!(!reloaded.minimize_to_tray);

        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn sqlite_migrates_legacy_series_plans_missing_start_date_and_roundtrips() {
        let temp_dir =
            std::env::temp_dir().join(format!("ays-sqlite-startdate-mig-{}", Uuid::new_v4()));
        fs::create_dir_all(&temp_dir).expect("temp_dir should be created");
        let storage = Storage::with_dir(&temp_dir);

        {
            let conn = Connection::open(storage.db_path()).expect("legacy db should open");
            conn.execute_batch(
                r#"
                CREATE TABLE series_plans (
                    id TEXT PRIMARY KEY,
                    name TEXT NOT NULL,
                    created_at TEXT NOT NULL,
                    is_active INTEGER NOT NULL,
                    topic TEXT NOT NULL,
                    min_episodes INTEGER NOT NULL,
                    min_duration_mins INTEGER NOT NULL,
                    max_duration_mins INTEGER NOT NULL,
                    episodes_per_day INTEGER NOT NULL,
                    default_publish_time TEXT NOT NULL DEFAULT '19:00',
                    language TEXT NOT NULL,
                    extra_instructions TEXT NOT NULL,
                    sort_order INTEGER NOT NULL DEFAULT 0
                );
                INSERT INTO series_plans (
                    id, name, created_at, is_active, topic, min_episodes,
                    min_duration_mins, max_duration_mins, episodes_per_day,
                    default_publish_time, language, extra_instructions, sort_order
                ) VALUES (
                    'plan-legacy-start', 'Legacy Start Plan', '2026-12-09T00:00:00Z', 1, 'Rust',
                    5, 3, 5, 1, '19:00', 'Vietnamese', '', 0
                );
                "#,
            )
            .expect("legacy series_plans table should be created");
        }

        let mut plans = storage
            .load_plans()
            .expect("load_plans should migrate missing start_date column cleanly");
        assert_eq!(plans.len(), 1);
        assert_eq!(plans[0].request.start_date, "");

        plans[0].request.start_date = "2026-12-20".to_string();
        storage
            .upsert_plan(&plans[0])
            .expect("upsert_plan with start_date should succeed");

        let reloaded = storage
            .load_plans()
            .expect("reload plans after saving start_date should succeed");
        assert_eq!(reloaded[0].request.start_date, "2026-12-20");

        let _ = fs::remove_dir_all(&temp_dir);
    }
}
