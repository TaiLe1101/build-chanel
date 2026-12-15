use std::collections::HashMap;
use std::path::Path;
use std::time::{Duration, Instant};

use anyhow::{anyhow, Context, Result};
use reqwest::header::{AUTHORIZATION, CONTENT_LENGTH, CONTENT_RANGE, CONTENT_TYPE};
use reqwest::{Client, StatusCode};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tiny_http::{Header, Response, Server};
use uuid::Uuid;

use crate::logger::AppLogger;
use crate::models::{
    AppSettings, TikTokCreatorInfo, TikTokPublishMode, TikTokPublishRequest, TikTokPublishResult,
};

pub const TIKTOK_OAUTH_BIND_ADDR: &str = "127.0.0.1:8766";
pub const TIKTOK_OAUTH_REDIRECT_URI: &str = "http://127.0.0.1:8766/tiktok/callback";
pub const TIKTOK_OAUTH_SCOPES: &str = "user.info.basic,video.publish,video.upload";

const TIKTOK_AUTH_URL: &str = "https://www.tiktok.com/v2/auth/authorize/";
const TIKTOK_TOKEN_URL: &str = "https://open.tiktokapis.com/v2/oauth/token/";
const TIKTOK_USER_INFO_URL: &str =
    "https://open.tiktokapis.com/v2/user/info/?fields=open_id,display_name,avatar_url";
const TIKTOK_CREATOR_INFO_URL: &str =
    "https://open.tiktokapis.com/v2/post/publish/creator_info/query/";
const TIKTOK_DIRECT_POST_INIT_URL: &str =
    "https://open.tiktokapis.com/v2/post/publish/video/init/";
const TIKTOK_INBOX_UPLOAD_INIT_URL: &str =
    "https://open.tiktokapis.com/v2/post/publish/inbox/video/init/";
const TIKTOK_PUBLISH_STATUS_URL: &str =
    "https://open.tiktokapis.com/v2/post/publish/status/fetch/";

const MAX_SINGLE_CHUNK_SIZE: u64 = 60 * 1024 * 1024; // 60 MB (safely under TikTok's 64,000,000-byte single-chunk cap)
const DEFAULT_CHUNK_SIZE: u64 = 10 * 1024 * 1024; // 10 MB (within TikTok's [5 MB, 64 MB] multi-chunk range)

#[derive(Debug, Clone)]
pub struct TikTokAuthTokens {
    pub access_token: String,
    pub refresh_token: String,
    pub open_id: String,
    pub display_name: String,
    pub avatar_url: String,
}

fn build_http_client(timeout_secs: u64) -> Result<Client> {
    Client::builder()
        .timeout(Duration::from_secs(timeout_secs))
        .build()
        .context("Failed to build HTTP client for TikTok API")
}

/// Generates a 64-character PKCE `code_verifier` (valid `[0-9a-f]`, within 43..=128 chars).
pub fn generate_pkce_verifier() -> String {
    format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple())
}

/// TikTok Login Kit for Desktop requires lowercase HEX-encoded SHA-256 for `code_challenge`
/// (with `code_challenge_method=S256`), NOT base64url.
pub fn compute_pkce_challenge_hex(verifier: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(verifier.as_bytes());
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(digest.len() * 2);
    for byte in digest {
        use std::fmt::Write;
        let _ = write!(&mut hex, "{:02x}", byte);
    }
    hex
}

/// Builds the TikTok Desktop OAuth2 PKCE authorization URL.
pub fn build_oauth_url(client_key: &str, state: &str, code_challenge: &str) -> String {
    format!(
        "{TIKTOK_AUTH_URL}?client_key={}&scope={}&response_type=code&redirect_uri={}&state={}&code_challenge={}&code_challenge_method=S256",
        urlencoding::encode(client_key.trim()),
        urlencoding::encode(TIKTOK_OAUTH_SCOPES),
        urlencoding::encode(TIKTOK_OAUTH_REDIRECT_URI),
        urlencoding::encode(state),
        urlencoding::encode(code_challenge),
    )
}

fn parse_query_params(url_path: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    if let Some((_, query)) = url_path.split_once('?') {
        for pair in query.split('&') {
            if pair.is_empty() {
                continue;
            }
            if let Some((k, v)) = pair.split_once('=') {
                let key = urlencoding::decode(k)
                    .map(|s| s.into_owned())
                    .unwrap_or_else(|_| k.to_string());
                let val = urlencoding::decode(v)
                    .map(|s| s.into_owned())
                    .unwrap_or_else(|_| v.to_string());
                map.insert(key, val);
            }
        }
    }
    map
}

/// Computes `(chunk_size, total_chunk_count)` conforming strictly to TikTok Content Posting API:
/// - Files <= 60 MB: uploaded as a single chunk with `chunk_size == file_size` and `total_chunk_count == 1`.
/// - Larger files: `total_chunk_count = floor(file_size / chunk_size)` (TikTok rejects ceil; the final
///   chunk absorbs any trailing remainder `< chunk_size`, staying well under TikTok's 128 MB last-chunk cap).
pub fn compute_upload_chunk_plan(file_size: u64) -> (u64, u64) {
    if file_size == 0 {
        return (0, 0);
    }
    if file_size <= MAX_SINGLE_CHUNK_SIZE {
        return (file_size, 1);
    }
    let chunks = (file_size / DEFAULT_CHUNK_SIZE).max(1);
    (DEFAULT_CHUNK_SIZE, chunks)
}

/// Builds the JSON payload for TikTok Direct Post (`/v2/post/publish/video/init/`).
pub fn build_direct_post_init_payload(
    req: &TikTokPublishRequest,
    file_size: u64,
    chunk_size: u64,
    total_chunk_count: u64,
) -> Result<Value> {
    let privacy_level = req
        .privacy_level
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| anyhow!("Vui lòng chọn Privacy Level trước khi đăng TikTok Direct Post."))?;

    let title: String = req.caption.trim().chars().take(2200).collect();

    Ok(json!({
        "post_info": {
            "title": title,
            "privacy_level": privacy_level,
            "disable_comment": !req.allow_comment,
            "disable_duet": !req.allow_duet,
            "disable_stitch": !req.allow_stitch,
            "video_cover_timestamp_ms": 1000
        },
        "source_info": {
            "source": "FILE_UPLOAD",
            "video_size": file_size,
            "chunk_size": chunk_size,
            "total_chunk_count": total_chunk_count
        }
    }))
}

/// Builds the JSON payload for TikTok Inbox Draft upload (`/v2/post/publish/inbox/video/init/`).
pub fn build_inbox_init_payload(
    file_size: u64,
    chunk_size: u64,
    total_chunk_count: u64,
) -> Value {
    json!({
        "source_info": {
            "source": "FILE_UPLOAD",
            "video_size": file_size,
            "chunk_size": chunk_size,
            "total_chunk_count": total_chunk_count
        }
    })
}

/// Runs the interactive TikTok Desktop OAuth 2.0 PKCE loopback flow on `127.0.0.1:8766`.
pub async fn authorize_oauth(
    settings: &AppSettings,
    logger: &AppLogger,
) -> Result<TikTokAuthTokens> {
    let client_key = settings.tiktok_client_key.trim().to_string();
    let client_secret = settings.tiktok_client_secret.trim().to_string();
    if client_key.is_empty() || client_secret.is_empty() {
        return Err(anyhow!(
            "Vui lòng nhập TikTok Client Key và Client Secret trong Settings trước khi kết nối."
        ));
    }

    let state = Uuid::new_v4().to_string();
    let code_verifier = generate_pkce_verifier();
    let code_challenge = compute_pkce_challenge_hex(&code_verifier);
    let auth_url = build_oauth_url(&client_key, &state, &code_challenge);

    logger.step(
        "TikTok/OAuth",
        format!("Khởi tạo server lắng nghe TikTok OAuth callback tại {TIKTOK_OAUTH_REDIRECT_URI}..."),
    );

    let server = Server::http(TIKTOK_OAUTH_BIND_ADDR).map_err(|err| {
        anyhow!("Không thể mở cổng {TIKTOK_OAUTH_BIND_ADDR} cho TikTok OAuth callback: {err}")
    })?;

    logger.info(
        "TikTok/OAuth",
        "Đang mở trình duyệt để đăng nhập TikTok (Login Kit + Content Posting API)...",
    );
    if let Err(err) = open::that(&auth_url) {
        logger.warn(
            "TikTok/OAuth",
            format!("Không thể tự mở trình duyệt ({err}). Hãy mở link đăng nhập thủ công."),
        );
    }

    let expected_state = state.clone();
    let code = tokio::task::spawn_blocking(move || -> Result<String> {
        let deadline = Instant::now() + Duration::from_secs(180);
        while Instant::now() < deadline {
            match server.recv_timeout(Duration::from_millis(400)) {
                Ok(Some(request)) => {
                    let url = request.url().to_string();
                    if !url.starts_with("/tiktok/callback") {
                        let _ = request.respond(Response::from_string("Not Found").with_status_code(404));
                        continue;
                    }
                    let params = parse_query_params(&url);
                    if let Some(err_code) = params.get("error") {
                        let desc = params
                            .get("error_description")
                            .cloned()
                            .unwrap_or_default();
                        let html = format!(
                            "<html><body style='font-family:sans-serif;background:#121212;color:#fff;padding:40px'><h2>Kết nối TikTok bị từ chối</h2><p>{err_code}: {desc}</p></body></html>"
                        );
                        let mut resp = Response::from_string(html).with_status_code(400);
                        if let Ok(h) = Header::from_bytes(&b"Content-Type"[..], &b"text/html; charset=utf-8"[..]) {
                            resp.add_header(h);
                        }
                        let _ = request.respond(resp);
                        return Err(anyhow!("TikTok OAuth bị từ chối ({err_code}): {desc}"));
                    }

                    let got_state = params.get("state").cloned().unwrap_or_default();
                    if got_state != expected_state {
                        let _ = request.respond(
                            Response::from_string("Invalid OAuth state").with_status_code(400),
                        );
                        return Err(anyhow!("TikTok OAuth state không khớp."));
                    }

                    let auth_code = params
                        .get("code")
                        .cloned()
                        .filter(|c| !c.is_empty())
                        .ok_or_else(|| anyhow!("TikTok OAuth callback thiếu authorization code"))?;

                    let html = "<html><body style='font-family:sans-serif;background:#121212;color:#fff;padding:40px'><h2>Kết nối TikTok thành công!</h2><p>Bạn có thể đóng tab này và quay lại Build Channel Studio.</p></body></html>";
                    let mut resp = Response::from_string(html).with_status_code(200);
                    if let Ok(h) = Header::from_bytes(&b"Content-Type"[..], &b"text/html; charset=utf-8"[..]) {
                        resp.add_header(h);
                    }
                    let _ = request.respond(resp);
                    return Ok(auth_code);
                }
                Ok(None) => continue,
                Err(err) => return Err(anyhow!("Lỗi nhận TikTok OAuth callback: {err}")),
            }
        }
        Err(anyhow!(
            "Hết thời gian chờ (180s) cho phản hồi đăng nhập TikTok OAuth."
        ))
    })
    .await
    .context("TikTok OAuth callback task panicked")??;

    logger.step(
        "TikTok/OAuth",
        "Đã nhận authorization code. Đang đổi sang TikTok access token...",
    );

    let client = build_http_client(30)?;
    let resp = client
        .post(TIKTOK_TOKEN_URL)
        .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
        .form(&[
            ("client_key", client_key.as_str()),
            ("client_secret", client_secret.as_str()),
            ("code", code.as_str()),
            ("grant_type", "authorization_code"),
            ("redirect_uri", TIKTOK_OAUTH_REDIRECT_URI),
            ("code_verifier", code_verifier.as_str()),
        ])
        .send()
        .await
        .context("Không thể gọi TikTok OAuth token endpoint")?;

    let status = resp.status();
    let body_text = resp.text().await.unwrap_or_default();
    if !status.is_success() {
        return Err(anyhow!(
            "Đổi TikTok OAuth token thất bại (HTTP {status}): {}",
            body_text.chars().take(300).collect::<String>()
        ));
    }

    let token_json: Value =
        serde_json::from_str(&body_text).context("Không thể parse JSON token từ TikTok")?;
    if let Some(err_code) = token_json.get("error").and_then(Value::as_str).filter(|s| !s.is_empty()) {
        let desc = token_json
            .get("error_description")
            .and_then(Value::as_str)
            .unwrap_or("");
        return Err(anyhow!("TikTok token error ({err_code}): {desc}"));
    }

    let access_token = token_json
        .get("access_token")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| anyhow!("TikTok OAuth response thiếu access_token"))?
        .to_string();
    let refresh_token = token_json
        .get("refresh_token")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| settings.tiktok_refresh_token.clone());
    let mut open_id = token_json
        .get("open_id")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();

    logger.step("TikTok/OAuth", "Đang lấy thông tin tài khoản TikTok (user.info.basic)...");
    let (fetched_open_id, display_name, avatar_url) = fetch_user_info(&client, &access_token)
        .await
        .unwrap_or_else(|_| (open_id.clone(), "TikTok Creator".to_string(), String::new()));
    if !fetched_open_id.is_empty() {
        open_id = fetched_open_id;
    }

    logger.success(
        "TikTok/OAuth",
        format!("Đã kết nối thành công tài khoản TikTok: '{display_name}'."),
    );

    Ok(TikTokAuthTokens {
        access_token,
        refresh_token,
        open_id,
        display_name,
        avatar_url,
    })
}

async fn fetch_user_info(client: &Client, access_token: &str) -> Result<(String, String, String)> {
    let resp = client
        .get(TIKTOK_USER_INFO_URL)
        .header(AUTHORIZATION, format!("Bearer {access_token}"))
        .send()
        .await
        .context("Failed to query TikTok user info API")?;

    if !resp.status().is_success() {
        return Err(anyhow!("TikTok user info API returned HTTP {}", resp.status()));
    }

    let body: Value = resp.json().await.context("Failed to parse TikTok user info JSON")?;
    let user = body
        .get("data")
        .and_then(|d| d.get("user"))
        .ok_or_else(|| anyhow!("TikTok user info response missing data.user"))?;

    let open_id = user
        .get("open_id")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let display_name = user
        .get("display_name")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("TikTok Creator")
        .to_string();
    let avatar_url = user
        .get("avatar_url")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();

    Ok((open_id, display_name, avatar_url))
}

/// Refreshes an expired TikTok access token using `settings.tiktok_refresh_token`.
/// Returns `(new_access_token, new_refresh_token)`.
pub async fn refresh_access_token(settings: &AppSettings) -> Result<(String, String)> {
    let client_key = settings.tiktok_client_key.trim();
    let client_secret = settings.tiktok_client_secret.trim();
    let refresh_token = settings.tiktok_refresh_token.trim();

    if client_key.is_empty() || client_secret.is_empty() || refresh_token.is_empty() {
        return Err(anyhow!(
            "Thiếu TikTok Client Key, Client Secret hoặc Refresh Token để làm mới access token."
        ));
    }

    let client = build_http_client(30)?;
    let resp = client
        .post(TIKTOK_TOKEN_URL)
        .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
        .form(&[
            ("client_key", client_key),
            ("client_secret", client_secret),
            ("grant_type", "refresh_token"),
            ("refresh_token", refresh_token),
        ])
        .send()
        .await
        .context("Failed to call TikTok token refresh endpoint")?;

    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    if !status.is_success() {
        return Err(anyhow!(
            "Làm mới TikTok access token thất bại (HTTP {status}): {}",
            text.chars().take(280).collect::<String>()
        ));
    }

    let parsed: Value =
        serde_json::from_str(&text).context("Failed to parse TikTok token refresh JSON")?;
    let access_token = parsed
        .get("access_token")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| anyhow!("TikTok refresh response missing access_token"))?
        .to_string();
    let new_refresh = parsed
        .get("refresh_token")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| refresh_token.to_string());

    Ok((access_token, new_refresh))
}

fn check_tiktok_api_error(body: &Value, context_label: &str) -> Result<()> {
    if let Some(err) = body.get("error") {
        let code = err.get("code").and_then(Value::as_str).unwrap_or("ok");
        if !code.is_empty() && !code.eq_ignore_ascii_case("ok") {
            let msg = err.get("message").and_then(Value::as_str).unwrap_or("");
            return Err(anyhow!("{context_label} ({code}): {msg}"));
        }
    }
    Ok(())
}

/// Queries `/v2/post/publish/creator_info/query/` as required by TikTok Direct Post UX Guidelines.
pub async fn query_creator_info(
    settings: &AppSettings,
    logger: &AppLogger,
) -> Result<(TikTokCreatorInfo, Option<(String, String)>)> {
    let mut access_token = settings.tiktok_access_token.trim().to_string();
    let mut refreshed: Option<(String, String)> = None;
    if access_token.is_empty() {
        if !settings.tiktok_refresh_token.trim().is_empty() {
            let (new_at, new_rt) = refresh_access_token(settings).await?;
            access_token = new_at.clone();
            refreshed = Some((new_at, new_rt));
        } else {
            return Err(anyhow!(
                "Chưa kết nối tài khoản TikTok. Vui lòng bấm 'Connect TikTok' trong Settings."
            ));
        }
    }

    let client = build_http_client(30)?;
    logger.step("TikTok/API", "Đang kiểm tra creator_info từ TikTok...");

    let mut resp = client
        .post(TIKTOK_CREATOR_INFO_URL)
        .header(AUTHORIZATION, format!("Bearer {access_token}"))
        .header(CONTENT_TYPE, "application/json; charset=UTF-8")
        .body("{}")
        .send()
        .await
        .context("Không thể gọi TikTok creator_info/query")?;

    if resp.status() == StatusCode::UNAUTHORIZED && !settings.tiktok_refresh_token.trim().is_empty()
    {
        logger.warn("TikTok/API", "TikTok access token hết hạn (401). Đang tự động làm mới...");
        let (new_at, new_rt) = refresh_access_token(settings).await?;
        access_token = new_at.clone();
        refreshed = Some((new_at, new_rt));
        resp = client
            .post(TIKTOK_CREATOR_INFO_URL)
            .header(AUTHORIZATION, format!("Bearer {access_token}"))
            .header(CONTENT_TYPE, "application/json; charset=UTF-8")
            .body("{}")
            .send()
            .await
            .context("Không thể gọi TikTok creator_info/query sau khi làm mới token")?;
    }

    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    if !status.is_success() {
        return Err(anyhow!(
            "TikTok creator_info/query thất bại (HTTP {status}): {}",
            text.chars().take(300).collect::<String>()
        ));
    }

    let body: Value =
        serde_json::from_str(&text).context("Không thể parse JSON từ TikTok creator_info/query")?;
    check_tiktok_api_error(&body, "TikTok creator_info/query lỗi")?;

    let data = body
        .get("data")
        .ok_or_else(|| anyhow!("TikTok creator_info response thiếu trường data"))?;

    let privacy_level_options = data
        .get("privacy_level_options")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();

    let info = TikTokCreatorInfo {
        creator_username: data
            .get("creator_username")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        creator_nickname: data
            .get("creator_nickname")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .unwrap_or(&settings.tiktok_display_name)
            .to_string(),
        creator_avatar_url: data
            .get("creator_avatar_url")
            .and_then(Value::as_str)
            .unwrap_or(&settings.tiktok_avatar_url)
            .to_string(),
        privacy_level_options,
        comment_disabled: data
            .get("comment_disabled")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        duet_disabled: data
            .get("duet_disabled")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        stitch_disabled: data
            .get("stitch_disabled")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        max_video_post_duration_sec: data
            .get("max_video_post_duration_sec")
            .and_then(Value::as_u64)
            .unwrap_or(600),
    };

    logger.success(
        "TikTok/API",
        format!(
            "Đã tải creator_info cho '{}' ({} mức privacy, tối đa {}s).",
            info.creator_nickname,
            info.privacy_level_options.len(),
            info.max_video_post_duration_sec
        ),
    );

    Ok((info, refreshed))
}

/// Uploads and publishes a local MP4 to TikTok via Content Posting API (`DirectPost` or `InboxDraft`).
pub async fn publish_video(
    settings: &AppSettings,
    req: &TikTokPublishRequest,
    logger: &AppLogger,
) -> Result<(TikTokPublishResult, Option<(String, String)>)> {
    if req.mode == TikTokPublishMode::DirectPost && !req.music_usage_confirmed {
        return Err(anyhow!(
            "Cần xác nhận TikTok Music Usage Confirmation trước khi đăng Direct Post."
        ));
    }

    let video_path = Path::new(req.video_path.trim());
    if !video_path.is_file() {
        return Err(anyhow!(
            "Không tìm thấy file video để đăng TikTok: '{}'",
            video_path.display()
        ));
    }

    let file_bytes = tokio::fs::read(video_path)
        .await
        .with_context(|| format!("Không thể đọc file video '{}'", video_path.display()))?;
    let file_size = file_bytes.len() as u64;
    if file_size == 0 {
        return Err(anyhow!("File video '{}' bị rỗng (0 bytes).", video_path.display()));
    }

    let mut access_token = settings.tiktok_access_token.trim().to_string();
    let mut refreshed: Option<(String, String)> = None;
    if access_token.is_empty() {
        if !settings.tiktok_refresh_token.trim().is_empty() {
            let (new_at, new_rt) = refresh_access_token(settings).await?;
            access_token = new_at.clone();
            refreshed = Some((new_at, new_rt));
        } else {
            return Err(anyhow!(
                "Chưa kết nối tài khoản TikTok. Vui lòng bấm 'Connect TikTok' trong Settings."
            ));
        }
    }

    let (chunk_size, total_chunk_count) = compute_upload_chunk_plan(file_size);
    let (init_url, payload) = match req.mode {
        TikTokPublishMode::DirectPost => (
            TIKTOK_DIRECT_POST_INIT_URL,
            build_direct_post_init_payload(req, file_size, chunk_size, total_chunk_count)?,
        ),
        TikTokPublishMode::InboxDraft => (
            TIKTOK_INBOX_UPLOAD_INIT_URL,
            build_inbox_init_payload(file_size, chunk_size, total_chunk_count),
        ),
    };

    let client = build_http_client(600)?;
    logger.step(
        "TikTok/Upload",
        format!(
            "Khởi tạo phiên {} ({:.2} MB, {} chunk)...",
            req.mode.label(),
            file_size as f64 / (1024.0 * 1024.0),
            total_chunk_count
        ),
    );

    let mut init_resp = client
        .post(init_url)
        .header(AUTHORIZATION, format!("Bearer {access_token}"))
        .header(CONTENT_TYPE, "application/json; charset=UTF-8")
        .json(&payload)
        .send()
        .await
        .context("Khởi tạo phiên upload TikTok thất bại")?;

    if init_resp.status() == StatusCode::UNAUTHORIZED
        && !settings.tiktok_refresh_token.trim().is_empty()
    {
        logger.warn("TikTok/Upload", "Access token hết hạn (401). Đang làm mới...");
        let (new_at, new_rt) = refresh_access_token(settings).await?;
        access_token = new_at.clone();
        refreshed = Some((new_at, new_rt));
        init_resp = client
            .post(init_url)
            .header(AUTHORIZATION, format!("Bearer {access_token}"))
            .header(CONTENT_TYPE, "application/json; charset=UTF-8")
            .json(&payload)
            .send()
            .await
            .context("Khởi tạo phiên upload TikTok thất bại sau khi làm mới token")?;
    }

    let init_status = init_resp.status();
    let init_text = init_resp.text().await.unwrap_or_default();
    if !init_status.is_success() {
        return Err(anyhow!(
            "TikTok upload init thất bại (HTTP {init_status}): {}",
            init_text.chars().take(320).collect::<String>()
        ));
    }

    let init_json: Value =
        serde_json::from_str(&init_text).context("Không thể parse JSON từ TikTok upload init")?;
    check_tiktok_api_error(&init_json, "TikTok upload init lỗi")?;

    let publish_id = init_json
        .get("data")
        .and_then(|d| d.get("publish_id"))
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| anyhow!("TikTok upload init thiếu publish_id"))?
        .to_string();
    let upload_url = init_json
        .get("data")
        .and_then(|d| d.get("upload_url"))
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| anyhow!("TikTok upload init thiếu upload_url"))?
        .to_string();

    // Upload binary chunks via PUT with Content-Range.
    let mut offset: u64 = 0;
    for idx in 0..total_chunk_count {
        let is_last = idx + 1 == total_chunk_count;
        let end_exclusive = if is_last {
            file_size
        } else {
            (offset + chunk_size).min(file_size)
        };
        let slice = file_bytes[offset as usize..end_exclusive as usize].to_vec();
        let slice_len = slice.len();
        let range_header = format!("bytes {}-{}/{}", offset, end_exclusive - 1, file_size);

        logger.info(
            "TikTok/Upload",
            format!(
                "Đang tải chunk {}/{} ({:.2} MB)...",
                idx + 1,
                total_chunk_count,
                slice_len as f64 / (1024.0 * 1024.0)
            ),
        );

        let put_resp = client
            .put(&upload_url)
            .header(CONTENT_TYPE, "video/mp4")
            .header(CONTENT_LENGTH, slice_len.to_string())
            .header(CONTENT_RANGE, range_header)
            .body(slice)
            .send()
            .await
            .with_context(|| format!("Lỗi upload chunk {}/{} lên TikTok", idx + 1, total_chunk_count))?;

        let put_status = put_resp.status();
        if !put_status.is_success() {
            let err_body = put_resp.text().await.unwrap_or_default();
            return Err(anyhow!(
                "Upload chunk {}/{} lên TikTok thất bại (HTTP {put_status}): {}",
                idx + 1,
                total_chunk_count,
                err_body.chars().take(240).collect::<String>()
            ));
        }

        offset = end_exclusive;
    }

    // Best-effort status check (up to 4 polls, 2s apart) so UI shows TikTok processing result.
    let mut status_message = match req.mode {
        TikTokPublishMode::DirectPost => "Đã tải lên TikTok Direct Post (đang xử lý).".to_string(),
        TikTokPublishMode::InboxDraft => "Đã gửi video vào TikTok Inbox (Bản nháp).".to_string(),
    };
    for _ in 0..4 {
        tokio::time::sleep(Duration::from_secs(2)).await;
        if let Ok(st_resp) = client
            .post(TIKTOK_PUBLISH_STATUS_URL)
            .header(AUTHORIZATION, format!("Bearer {access_token}"))
            .header(CONTENT_TYPE, "application/json; charset=UTF-8")
            .json(&json!({ "publish_id": publish_id }))
            .send()
            .await
        {
            if let Ok(st_json) = st_resp.json::<Value>().await {
                if let Some(st) = st_json
                    .get("data")
                    .and_then(|d| d.get("status"))
                    .and_then(Value::as_str)
                {
                    status_message = format!("TikTok status: {st}");
                    if matches!(
                        st,
                        "PUBLISH_COMPLETE" | "SEND_TO_USER_INBOX" | "FAILED"
                    ) {
                        if st == "FAILED" {
                            let reason = st_json
                                .get("data")
                                .and_then(|d| d.get("fail_reason"))
                                .and_then(Value::as_str)
                                .unwrap_or("unknown");
                            return Err(anyhow!("TikTok báo lỗi xử lý video: {reason}"));
                        }
                        break;
                    }
                }
            }
        }
    }

    logger.success(
        "TikTok/Upload",
        format!("Hoàn tất gửi video lên TikTok (publish_id={publish_id}, {status_message})."),
    );

    Ok((
        TikTokPublishResult {
            plan_id: req.plan_id.clone(),
            episode_id: req.episode_id.clone(),
            publish_id,
            mode: req.mode,
            status_message,
        },
        refreshed,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pkce_challenge_uses_lowercase_hex_sha256() {
        // Known SHA-256 of "abc"
        let challenge = compute_pkce_challenge_hex("abc");
        assert_eq!(
            challenge,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(challenge.len(), 64);
    }

    #[test]
    fn build_oauth_url_contains_desktop_redirect_and_pkce() {
        let url = build_oauth_url("test-client-key", "state-xyz", "deadbeef");
        assert!(url.starts_with(TIKTOK_AUTH_URL));
        assert!(url.contains("client_key=test-client-key"));
        assert!(url.contains("redirect_uri=http%3A%2F%2F127.0.0.1%3A8766%2Ftiktok%2Fcallback"));
        assert!(url.contains("code_challenge=deadbeef"));
        assert!(url.contains("code_challenge_method=S256"));
        assert!(url.contains("video.publish"));
        assert!(url.contains("video.upload"));
        assert!(url.contains("user.info.basic"));
    }

    #[test]
    fn compute_upload_chunk_plan_respects_tiktok_min_chunk_rules() {
        assert_eq!(compute_upload_chunk_plan(0), (0, 0));
        assert_eq!(
            compute_upload_chunk_plan(3 * 1024 * 1024),
            (3 * 1024 * 1024, 1)
        );
        assert_eq!(
            compute_upload_chunk_plan(12 * 1024 * 1024),
            (12 * 1024 * 1024, 1)
        );
        assert_eq!(
            compute_upload_chunk_plan(16 * 1024 * 1024),
            (16 * 1024 * 1024, 1)
        );
        assert_eq!(
            compute_upload_chunk_plan(60 * 1024 * 1024),
            (60 * 1024 * 1024, 1)
        );
        // 76 MB (> 60 MB) -> floor(76 / 10) = 7 chunks (last chunk absorbs 6 MB -> 16 MB <= 128 MB)
        assert_eq!(
            compute_upload_chunk_plan(76 * 1024 * 1024),
            (10 * 1024 * 1024, 7)
        );
    }

    #[test]
    fn direct_post_payload_requires_explicit_privacy_level() {
        let req = TikTokPublishRequest {
            plan_id: "p1".to_string(),
            episode_id: "e1".to_string(),
            video_path: "ep_01_9x16.mp4".to_string(),
            caption: "Rust vs C++ #rust".to_string(),
            privacy_level: None,
            allow_comment: false,
            allow_duet: false,
            allow_stitch: false,
            mode: TikTokPublishMode::DirectPost,
            music_usage_confirmed: true,
        };
        assert!(build_direct_post_init_payload(&req, 1024, 1024, 1).is_err());

        let mut ok_req = req;
        ok_req.privacy_level = Some("SELF_ONLY".to_string());
        ok_req.allow_comment = true;
        let payload = build_direct_post_init_payload(&ok_req, 1024, 1024, 1).unwrap();
        assert_eq!(payload["post_info"]["privacy_level"], "SELF_ONLY");
        assert_eq!(payload["post_info"]["disable_comment"], false);
        assert_eq!(payload["post_info"]["disable_duet"], true);
        assert_eq!(payload["post_info"]["disable_stitch"], true);
        assert_eq!(payload["source_info"]["source"], "FILE_UPLOAD");
    }
}
