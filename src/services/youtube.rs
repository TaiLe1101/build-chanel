use std::collections::HashMap;
use std::path::Path;
use std::time::{Duration, Instant};

use anyhow::{anyhow, Context, Result};
use reqwest::header::{AUTHORIZATION, CONTENT_LENGTH, CONTENT_TYPE, LOCATION};
use reqwest::{Client, StatusCode};
use serde_json::{json, Value};
use tiny_http::{Header, Response, Server};
use uuid::Uuid;

use crate::logger::AppLogger;
use crate::models::{AppSettings, Episode, YouTubePlaylistInfo};

pub const OAUTH_BIND_ADDR: &str = "127.0.0.1:8765";
pub const OAUTH_REDIRECT_URI: &str = "http://127.0.0.1:8765/oauth2callback";
const OAUTH_SCOPES: &str = "https://www.googleapis.com/auth/youtube.upload https://www.googleapis.com/auth/youtube.readonly https://www.googleapis.com/auth/youtube.force-ssl";
const GOOGLE_AUTH_URL: &str = "https://accounts.google.com/o/oauth2/v2/auth";
const GOOGLE_TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
const YOUTUBE_CHANNELS_URL: &str =
    "https://www.googleapis.com/youtube/v3/channels?part=snippet&mine=true";
const YOUTUBE_PLAYLISTS_URL: &str =
    "https://www.googleapis.com/youtube/v3/playlists?part=snippet,contentDetails,status&mine=true&maxResults=50";
const YOUTUBE_PLAYLIST_ITEMS_URL: &str =
    "https://www.googleapis.com/youtube/v3/playlistItems?part=snippet";
const YOUTUBE_RESUMABLE_UPLOAD_URL: &str =
    "https://www.googleapis.com/upload/youtube/v3/videos?uploadType=resumable&part=snippet,status";
const YOUTUBE_THUMBNAIL_UPLOAD_URL: &str =
    "https://www.googleapis.com/upload/youtube/v3/thumbnails/set";

fn build_http_client(timeout_secs: u64) -> Result<Client> {
    Client::builder()
        .timeout(Duration::from_secs(timeout_secs))
        .build()
        .context("Failed to build HTTP client for YouTube API")
}

/// Builds the Google OAuth2 authorization URL with offline access and consent prompt.
pub fn build_oauth_url(client_id: &str, state: &str) -> String {
    format!(
        "{GOOGLE_AUTH_URL}?client_id={}&redirect_uri={}&response_type=code&scope={}&access_type=offline&prompt=consent&state={}",
        urlencoding::encode(client_id.trim()),
        urlencoding::encode(OAUTH_REDIRECT_URI),
        urlencoding::encode(OAUTH_SCOPES),
        urlencoding::encode(state),
    )
}

/// Parses URL query parameters from a callback target such as `/oauth2callback?code=abc&state=xyz`.
pub fn parse_query_params(url_path: &str) -> HashMap<String, String> {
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

/// Builds the YouTube Data API v3 metadata JSON payload for an episode upload.
pub fn build_upload_metadata(settings: &AppSettings, episode: &Episode) -> Value {
    // YouTube enforces a 100-character maximum on video titles.
    let safe_title: String = episode.title.trim().chars().take(100).collect();
    let title = if safe_title.is_empty() {
        format!("Episode {}", episode.index)
    } else {
        safe_title
    };

    // YouTube enforces a 5000-character maximum on descriptions.
    let description: String = episode.description.trim().chars().take(5000).collect();

    // Filter empty tags and cap total tags reasonably.
    let tags: Vec<String> = episode
        .tags
        .iter()
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
        .take(20)
        .collect();

    json!({
        "snippet": {
            "title": title,
            "description": description,
            "tags": tags,
            "categoryId": "27"
        },
        "status": {
            "privacyStatus": settings.default_privacy.as_str(),
            "selfDeclaredMadeForKids": false
        }
    })
}

/// Runs the interactive Google OAuth2 Desktop flow on `127.0.0.1:8765`, exchanges the
/// authorization code for tokens, and fetches the authenticated YouTube channel title.
///
/// Returns `(access_token, refresh_token, channel_name)`.
pub async fn authorize_oauth(
    settings: &AppSettings,
    logger: &AppLogger,
) -> Result<(String, String, String)> {
    let client_id = settings.youtube_client_id.trim().to_string();
    let client_secret = settings.youtube_client_secret.trim().to_string();
    if client_id.is_empty() || client_secret.is_empty() {
        return Err(anyhow!(
            "Thiếu YouTube OAuth Client ID hoặc Client Secret. Vui lòng nhập trong Settings."
        ));
    }

    let state = Uuid::new_v4().to_string();
    let auth_url = build_oauth_url(&client_id, &state);

    logger.step(
        "YouTube/OAuth",
        format!("Khởi động local callback server tại {OAUTH_REDIRECT_URI}..."),
    );

    let expected_state = state.clone();
    let url_to_open = auth_url.clone();
    let logger_clone = logger.clone();

    let code = tokio::task::spawn_blocking(move || -> Result<String> {
        let server = Server::http(OAUTH_BIND_ADDR).map_err(|e| {
            anyhow!("Không thể mở cổng {OAUTH_BIND_ADDR} cho OAuth callback: {e}")
        })?;

        logger_clone.step(
            "YouTube/OAuth",
            "Đang mở trình duyệt để bạn đăng nhập và cấp quyền YouTube...",
        );

        if let Err(err) = open::that(&url_to_open) {
            logger_clone.warn(
                "YouTube/OAuth",
                format!(
                    "Không thể tự mở trình duyệt ({err}). Hãy mở URL sau thủ công: {url_to_open}"
                ),
            );
        }

        let deadline = Instant::now() + Duration::from_secs(180);

        while Instant::now() < deadline {
            match server.recv_timeout(Duration::from_secs(1)) {
                Ok(Some(request)) => {
                    let req_url = request.url().to_string();
                    if !req_url.starts_with("/oauth2callback") {
                        let resp = Response::from_string("Not Found").with_status_code(404);
                        let _ = request.respond(resp);
                        continue;
                    }

                    let params = parse_query_params(&req_url);
                    if let Some(err_param) = params.get("error") {
                        let html = format!(
                            "<!doctype html><html><body style='font-family:Segoe UI,sans-serif;padding:40px;background:#0f172a;color:#f8fafc;'>\
                             <h2>Authorization Cancelled</h2><p>Google returned error: <code>{err_param}</code>.</p>\
                             <p>You can close this tab and return to Auto YouTube Studio.</p></body></html>"
                        );
                        let header =
                            Header::from_bytes("Content-Type", "text/html; charset=utf-8").unwrap();
                        let _ = request.respond(Response::from_string(html).with_header(header));
                        return Err(anyhow!("Google OAuth trả về lỗi: {err_param}"));
                    }

                    if params.get("state").map(String::as_str) != Some(expected_state.as_str()) {
                        let resp =
                            Response::from_string("Invalid OAuth state parameter").with_status_code(400);
                        let _ = request.respond(resp);
                        return Err(anyhow!("OAuth state mismatch (possible CSRF)."));
                    }

                    if let Some(code) = params.get("code").filter(|c| !c.is_empty()) {
                        let html = "<!doctype html><html><body style='font-family:Segoe UI,sans-serif;padding:48px;background:#0f172a;color:#f8fafc;text-align:center;'>\
                                    <h1 style='color:#38bdf8;'>Auto YouTube Studio</h1>\
                                    <h2>Kết nối YouTube thành công!</h2>\
                                    <p>Bạn có thể đóng tab trình duyệt này và quay lại ứng dụng.</p>\
                                    </body></html>";
                        let header =
                            Header::from_bytes("Content-Type", "text/html; charset=utf-8").unwrap();
                        let _ = request.respond(Response::from_string(html).with_header(header));
                        return Ok(code.clone());
                    }

                    let resp = Response::from_string("Missing authorization code").with_status_code(400);
                    let _ = request.respond(resp);
                }
                Ok(None) => continue,
                Err(err) => {
                    return Err(anyhow!("Lỗi nhận OAuth callback: {err}"));
                }
            }
        }

        Err(anyhow!(
            "Hết thời gian chờ (180s) cho phản hồi đăng nhập Google OAuth."
        ))
    })
    .await
    .context("OAuth callback task panicked")??;

    logger.step("YouTube/OAuth", "Đã nhận authorization code. Đang đổi sang access token...");

    let client = build_http_client(30)?;
    let token_resp = client
        .post(GOOGLE_TOKEN_URL)
        .form(&[
            ("code", code.as_str()),
            ("client_id", client_id.as_str()),
            ("client_secret", client_secret.as_str()),
            ("redirect_uri", OAUTH_REDIRECT_URI),
            ("grant_type", "authorization_code"),
        ])
        .send()
        .await
        .context("Không thể gọi Google OAuth token endpoint")?;

    let status = token_resp.status();
    let token_text = token_resp.text().await.unwrap_or_default();
    if !status.is_success() {
        return Err(anyhow!(
            "Đổi OAuth token thất bại (HTTP {status}): {}",
            token_text.chars().take(300).collect::<String>()
        ));
    }

    let token_json: Value =
        serde_json::from_str(&token_text).context("Không thể parse JSON token từ Google")?;

    let access_token = token_json
        .get("access_token")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| anyhow!("Google OAuth response thiếu access_token"))?
        .to_string();

    let refresh_token = token_json
        .get("refresh_token")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| settings.youtube_refresh_token.clone());

    logger.step("YouTube/OAuth", "Đang lấy thông tin kênh YouTube đã liên kết...");
    let channel_name = fetch_channel_title(&client, &access_token)
        .await
        .unwrap_or_else(|_| "Connected YouTube Channel".to_string());

    logger.success(
        "YouTube/OAuth",
        format!("Đã kết nối thành công kênh YouTube: '{channel_name}'."),
    );

    Ok((access_token, refresh_token, channel_name))
}

async fn fetch_channel_title(client: &Client, access_token: &str) -> Result<String> {
    let resp = client
        .get(YOUTUBE_CHANNELS_URL)
        .header(AUTHORIZATION, format!("Bearer {access_token}"))
        .send()
        .await
        .context("Failed to query YouTube channels API")?;

    if !resp.status().is_success() {
        return Err(anyhow!(
            "YouTube channels API returned HTTP {}",
            resp.status()
        ));
    }

    let body: Value = resp
        .json()
        .await
        .context("Failed to parse YouTube channels JSON")?;

    let title = body
        .get("items")
        .and_then(Value::as_array)
        .and_then(|arr| arr.first())
        .and_then(|item| item.get("snippet"))
        .and_then(|snippet| snippet.get("title"))
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow!("No YouTube channel found on this Google account"))?;

    Ok(title.to_string())
}

/// Refreshes an expired YouTube OAuth2 access token using `settings.youtube_refresh_token`.
pub async fn refresh_access_token(settings: &AppSettings) -> Result<String> {
    let client_id = settings.youtube_client_id.trim();
    let client_secret = settings.youtube_client_secret.trim();
    let refresh_token = settings.youtube_refresh_token.trim();

    if client_id.is_empty() || client_secret.is_empty() || refresh_token.is_empty() {
        return Err(anyhow!(
            "Thiếu Client ID, Client Secret hoặc Refresh Token để làm mới YouTube access token."
        ));
    }

    let client = build_http_client(30)?;
    let resp = client
        .post(GOOGLE_TOKEN_URL)
        .form(&[
            ("client_id", client_id),
            ("client_secret", client_secret),
            ("refresh_token", refresh_token),
            ("grant_type", "refresh_token"),
        ])
        .send()
        .await
        .context("Failed to call Google token refresh endpoint")?;

    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    if !status.is_success() {
        return Err(anyhow!(
            "Làm mới YouTube access token thất bại (HTTP {status}): {}",
            text.chars().take(280).collect::<String>()
        ));
    }

    let parsed: Value =
        serde_json::from_str(&text).context("Failed to parse token refresh JSON")?;
    let access_token = parsed
        .get("access_token")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| anyhow!("Token refresh response missing access_token"))?;

    Ok(access_token.to_string())
}

/// Uploads an MP4 video file to YouTube using the official YouTube Data API v3
/// Resumable Upload protocol.
///
/// Returns `(video_id, youtube_url)`.
pub async fn upload_video(
    settings: &AppSettings,
    episode: &Episode,
    video_path: &Path,
    logger: &AppLogger,
) -> Result<(String, String)> {
    if !video_path.exists() {
        return Err(anyhow!(
            "Không tìm thấy file video để upload: '{}'",
            video_path.display()
        ));
    }

    let mut access_token = settings.youtube_access_token.trim().to_string();
    if access_token.is_empty() {
        if !settings.youtube_refresh_token.trim().is_empty() {
            logger.step("YouTube/Upload", "Access token trống, đang làm mới bằng refresh token...");
            access_token = refresh_access_token(settings).await?;
        } else {
            return Err(anyhow!(
                "Chưa kết nối tài khoản YouTube OAuth. Vui lòng bấm 'Connect YouTube' trong Settings."
            ));
        }
    }

    let file_bytes = tokio::fs::read(video_path)
        .await
        .with_context(|| format!("Không thể đọc file video '{}'", video_path.display()))?;
    let file_len = file_bytes.len();
    if file_len == 0 {
        return Err(anyhow!("File video '{}' bị rỗng (0 bytes).", video_path.display()));
    }

    let metadata = build_upload_metadata(settings, episode);
    let client = build_http_client(600)?;

    logger.step(
        "YouTube/Upload",
        format!(
            "Khởi tạo phiên Resumable Upload cho Tập #{} ({:.2} MB, privacy: {})...",
            episode.index,
            file_len as f64 / (1024.0 * 1024.0),
            settings.default_privacy.as_str()
        ),
    );

    // Step 1: Initiate resumable upload session (retry once after refreshing token on 401).
    let mut init_resp = initiate_resumable_session(&client, &access_token, &metadata, file_len).await?;
    if init_resp.status() == StatusCode::UNAUTHORIZED && !settings.youtube_refresh_token.trim().is_empty() {
        logger.warn(
            "YouTube/Upload",
            "Access token hết hạn (401). Đang tự động làm mới token...",
        );
        access_token = refresh_access_token(settings).await?;
        init_resp = initiate_resumable_session(&client, &access_token, &metadata, file_len).await?;
    }

    let init_status = init_resp.status();
    if !init_status.is_success() {
        let err_body = init_resp.text().await.unwrap_or_default();
        return Err(anyhow!(
            "Khởi tạo YouTube resumable upload thất bại (HTTP {init_status}): {}",
            err_body.chars().take(300).collect::<String>()
        ));
    }

    let upload_url = init_resp
        .headers()
        .get(LOCATION)
        .and_then(|v| v.to_str().ok())
        .ok_or_else(|| anyhow!("YouTube API không trả về header 'Location' cho resumable upload"))?
        .to_string();

    logger.step(
        "YouTube/Upload",
        format!("Đang tải dữ liệu MP4 lên YouTube ({file_len} bytes)..."),
    );

    // Step 2: PUT the MP4 bytes to the resumable upload URL.
    let put_resp = client
        .put(&upload_url)
        .header(AUTHORIZATION, format!("Bearer {access_token}"))
        .header(CONTENT_TYPE, "video/mp4")
        .header(CONTENT_LENGTH, file_len.to_string())
        .body(file_bytes)
        .send()
        .await
        .context("Gửi dữ liệu MP4 tới YouTube upload URL thất bại")?;

    let put_status = put_resp.status();
    let put_body = put_resp.text().await.unwrap_or_default();
    if !put_status.is_success() {
        return Err(anyhow!(
            "YouTube upload thất bại (HTTP {put_status}): {}",
            put_body.chars().take(300).collect::<String>()
        ));
    }

    let parsed: Value = serde_json::from_str(&put_body)
        .context("Không thể parse JSON phản hồi sau khi upload YouTube")?;
    let video_id = parsed
        .get("id")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| anyhow!("Phản hồi YouTube upload thiếu trường 'id'"))?
        .to_string();

    let youtube_url = format!("https://youtu.be/{video_id}");
    logger.success(
        "YouTube/Upload",
        format!("Upload Tập #{} thành công! Link: {youtube_url}", episode.index),
    );

    Ok((video_id, youtube_url))
}

/// Uploads a custom thumbnail image (`image/png` or `image/jpeg`) for an already-uploaded
/// YouTube video via `POST https://www.googleapis.com/upload/youtube/v3/thumbnails/set`.
pub async fn upload_thumbnail(
    settings: &AppSettings,
    video_id: &str,
    thumbnail_path: &Path,
    logger: &AppLogger,
) -> Result<()> {
    let clean_video_id = video_id.trim();
    if clean_video_id.is_empty() {
        return Err(anyhow!("Thiếu YouTube video_id để upload thumbnail."));
    }
    if !thumbnail_path.exists() {
        return Err(anyhow!(
            "Không tìm thấy file thumbnail để upload: '{}'",
            thumbnail_path.display()
        ));
    }

    let image_bytes = tokio::fs::read(thumbnail_path)
        .await
        .with_context(|| format!("Không thể đọc file thumbnail '{}'", thumbnail_path.display()))?;
    if image_bytes.is_empty() {
        return Err(anyhow!(
            "File thumbnail '{}' bị rỗng (0 bytes).",
            thumbnail_path.display()
        ));
    }

    let mut access_token = settings.youtube_access_token.trim().to_string();
    if access_token.is_empty() {
        if !settings.youtube_refresh_token.trim().is_empty() {
            logger.step(
                "YouTube/Thumbnail",
                "Access token trống, đang làm mới bằng refresh token...",
            );
            access_token = refresh_access_token(settings).await?;
        } else {
            return Err(anyhow!(
                "Chưa kết nối tài khoản YouTube OAuth để upload thumbnail."
            ));
        }
    }

    let content_type = match thumbnail_path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .as_deref()
    {
        Some("jpg") | Some("jpeg") => "image/jpeg",
        _ => "image/png",
    };

    let url = format!(
        "{YOUTUBE_THUMBNAIL_UPLOAD_URL}?videoId={}&uploadType=media",
        urlencoding::encode(clean_video_id)
    );
    let client = build_http_client(120)?;

    logger.step(
        "YouTube/Thumbnail",
        format!(
            "Đang upload custom thumbnail ({:.1} KB) cho video '{clean_video_id}'...",
            image_bytes.len() as f64 / 1024.0
        ),
    );

    let mut resp = client
        .post(&url)
        .header(AUTHORIZATION, format!("Bearer {access_token}"))
        .header(CONTENT_TYPE, content_type)
        .header(CONTENT_LENGTH, image_bytes.len().to_string())
        .body(image_bytes.clone())
        .send()
        .await
        .context("Gửi ảnh thumbnail tới YouTube API thất bại")?;

    if resp.status() == StatusCode::UNAUTHORIZED
        && !settings.youtube_refresh_token.trim().is_empty()
    {
        logger.warn(
            "YouTube/Thumbnail",
            "Access token hết hạn (401). Đang tự động làm mới token...",
        );
        access_token = refresh_access_token(settings).await?;
        resp = client
            .post(&url)
            .header(AUTHORIZATION, format!("Bearer {access_token}"))
            .header(CONTENT_TYPE, content_type)
            .header(CONTENT_LENGTH, image_bytes.len().to_string())
            .body(image_bytes)
            .send()
            .await
            .context("Gửi ảnh thumbnail tới YouTube API thất bại sau khi làm mới token")?;
    }

    let status = resp.status();
    if !status.is_success() {
        let err_body = resp.text().await.unwrap_or_default();
        return Err(anyhow!(
            "Upload thumbnail YouTube thất bại (HTTP {status}): {}",
            err_body.chars().take(300).collect::<String>()
        ));
    }

    logger.success(
        "YouTube/Thumbnail",
        format!("Đã gắn custom thumbnail cho video '{clean_video_id}' thành công!"),
    );

    Ok(())
}

async fn initiate_resumable_session(
    client: &Client,
    access_token: &str,
    metadata: &Value,
    file_len: usize,
) -> Result<reqwest::Response> {
    client
        .post(YOUTUBE_RESUMABLE_UPLOAD_URL)
        .header(AUTHORIZATION, format!("Bearer {access_token}"))
        .header(CONTENT_TYPE, "application/json; charset=UTF-8")
        .header("X-Upload-Content-Length", file_len.to_string())
        .header("X-Upload-Content-Type", "video/mp4")
        .json(metadata)
        .send()
        .await
        .context("Failed to initiate YouTube resumable upload session")
}

/// Parses a `playlists.list` JSON response body into `(playlists, next_page_token)`.
pub fn parse_playlists_response(raw: &str) -> Result<(Vec<YouTubePlaylistInfo>, Option<String>)> {
    let parsed: Value =
        serde_json::from_str(raw).context("Không thể phân tích JSON danh sách YouTube Playlist")?;
    let next_page = parsed
        .get("nextPageToken")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    let mut out = Vec::new();
    if let Some(items) = parsed.get("items").and_then(Value::as_array) {
        for item in items {
            let id = item
                .get("id")
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("");
            if id.is_empty() {
                continue;
            }
            let title = item
                .pointer("/snippet/title")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(id);
            let item_count = item
                .pointer("/contentDetails/itemCount")
                .and_then(Value::as_u64)
                .unwrap_or(0);
            let privacy_status = item
                .pointer("/status/privacyStatus")
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("")
                .to_string();
            out.push(YouTubePlaylistInfo {
                id: id.to_string(),
                title: title.to_string(),
                item_count,
                privacy_status,
            });
        }
    }
    Ok((out, next_page))
}

/// Builds the JSON payload for `POST /youtube/v3/playlistItems?part=snippet`.
pub fn build_playlist_item_payload(playlist_id: &str, video_id: &str) -> Value {
    json!({
        "snippet": {
            "playlistId": playlist_id.trim(),
            "resourceId": {
                "kind": "youtube#video",
                "videoId": video_id.trim()
            }
        }
    })
}

/// Fetches the authenticated channel's YouTube playlists via `playlists.list?mine=true`.
/// Returns `(playlists, refreshed_access_token)`.
pub async fn fetch_playlists(
    settings: &AppSettings,
    logger: &AppLogger,
) -> Result<(Vec<YouTubePlaylistInfo>, Option<String>)> {
    if !settings.has_youtube_oauth() {
        return Err(anyhow!(
            "Chưa kết nối tài khoản YouTube OAuth2. Vui lòng vào Cài đặt -> Kết nối YouTube trước."
        ));
    }

    let client = build_http_client(30)?;
    let mut refreshed_token: Option<String> = None;
    let mut access_token = settings.youtube_access_token.trim().to_string();
    if access_token.is_empty() {
        let fresh = refresh_access_token(settings).await?;
        refreshed_token = Some(fresh.clone());
        access_token = fresh;
    }

    logger.step("YouTube/Playlist", "Đang tải danh sách YouTube Playlist...");

    let mut all_playlists: Vec<YouTubePlaylistInfo> = Vec::new();
    let mut page_token: Option<String> = None;

    for _page in 0..4 {
        let url = match &page_token {
            Some(tok) => format!(
                "{YOUTUBE_PLAYLISTS_URL}&pageToken={}",
                urlencoding::encode(tok)
            ),
            None => YOUTUBE_PLAYLISTS_URL.to_string(),
        };

        let mut resp = client
            .get(&url)
            .header(AUTHORIZATION, format!("Bearer {access_token}"))
            .send()
            .await
            .context("Failed to call YouTube playlists.list")?;

        if resp.status() == StatusCode::UNAUTHORIZED
            && !settings.youtube_refresh_token.trim().is_empty()
        {
            logger.info(
                "YouTube/Playlist",
                "YouTube access token hết hạn — đang tự động làm mới...",
            );
            let fresh = refresh_access_token(settings).await?;
            refreshed_token = Some(fresh.clone());
            access_token = fresh;
            resp = client
                .get(&url)
                .header(AUTHORIZATION, format!("Bearer {access_token}"))
                .send()
                .await
                .context("Failed to retry YouTube playlists.list after token refresh")?;
        }

        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        if !status.is_success() {
            let hint = if status == StatusCode::FORBIDDEN {
                " (Nếu báo thiếu quyền scope, hãy vào Cài đặt -> Kết nối lại tài khoản YouTube để cấp quyền youtube.force-ssl)"
            } else {
                ""
            };
            return Err(anyhow!(
                "Tải danh sách YouTube Playlist thất bại (HTTP {status}){hint}: {}",
                body.chars().take(280).collect::<String>()
            ));
        }

        let (batch, next) = parse_playlists_response(&body)?;
        all_playlists.extend(batch);
        if next.is_none() {
            break;
        }
        page_token = next;
    }

    logger.success(
        "YouTube/Playlist",
        format!("Đã tải {} YouTube Playlist từ kênh của bạn.", all_playlists.len()),
    );

    Ok((all_playlists, refreshed_token))
}

/// Inserts an uploaded video into a YouTube playlist via `playlistItems.insert`.
/// Returns `Some(new_access_token)` if the token was refreshed during the call.
pub async fn add_video_to_playlist(
    settings: &AppSettings,
    playlist_id: &str,
    video_id: &str,
    logger: &AppLogger,
) -> Result<Option<String>> {
    let pid = playlist_id.trim();
    let vid = video_id.trim();
    if pid.is_empty() || vid.is_empty() {
        return Ok(None);
    }

    let client = build_http_client(30)?;
    let mut refreshed_token: Option<String> = None;
    let mut access_token = settings.youtube_access_token.trim().to_string();
    if access_token.is_empty() {
        let fresh = refresh_access_token(settings).await?;
        refreshed_token = Some(fresh.clone());
        access_token = fresh;
    }

    let payload = build_playlist_item_payload(pid, vid);
    logger.step(
        "YouTube/Playlist",
        format!("Đang thêm video '{vid}' vào Playlist '{pid}'..."),
    );

    let mut resp = client
        .post(YOUTUBE_PLAYLIST_ITEMS_URL)
        .header(AUTHORIZATION, format!("Bearer {access_token}"))
        .header(CONTENT_TYPE, "application/json; charset=UTF-8")
        .json(&payload)
        .send()
        .await
        .context("Failed to call YouTube playlistItems.insert")?;

    if resp.status() == StatusCode::UNAUTHORIZED
        && !settings.youtube_refresh_token.trim().is_empty()
    {
        let fresh = refresh_access_token(settings).await?;
        refreshed_token = Some(fresh.clone());
        access_token = fresh;
        resp = client
            .post(YOUTUBE_PLAYLIST_ITEMS_URL)
            .header(AUTHORIZATION, format!("Bearer {access_token}"))
            .header(CONTENT_TYPE, "application/json; charset=UTF-8")
            .json(&payload)
            .send()
            .await
            .context("Failed to retry YouTube playlistItems.insert after token refresh")?;
    }

    let status = resp.status();
    let body = resp.text().await.unwrap_or_default();
    if !status.is_success() {
        let hint = if status == StatusCode::FORBIDDEN {
            " — Hãy vào Cài đặt -> Kết nối lại YouTube để cấp quyền 'youtube.force-ssl'."
        } else {
            ""
        };
        return Err(anyhow!(
            "Thêm video vào Playlist thất bại (HTTP {status}){hint}: {}",
            body.chars().take(280).collect::<String>()
        ));
    }

    logger.success(
        "YouTube/Playlist",
        format!("Đã thêm video '{vid}' vào Playlist '{pid}' thành công!"),
    );

    Ok(refreshed_token)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::VideoPrivacy;

    #[test]
    fn build_oauth_url_contains_required_params() {
        let url = build_oauth_url("my-client-id.apps.googleusercontent.com", "state-123");
        assert!(url.starts_with(GOOGLE_AUTH_URL));
        assert!(url.contains("client_id=my-client-id.apps.googleusercontent.com"));
        assert!(url.contains("access_type=offline"));
        assert!(url.contains("prompt=consent"));
        assert!(url.contains("state=state-123"));
        assert!(url.contains("youtube.upload"));
        assert!(url.contains("youtube.force-ssl"));
    }

    #[test]
    fn parse_playlists_response_extracts_items_and_next_page() {
        let raw = r#"{
            "nextPageToken": "PAGE_2",
            "items": [
                {
                    "id": "PL12345",
                    "snippet": { "title": "Học Rust Thực Chiến" },
                    "contentDetails": { "itemCount": 12 },
                    "status": { "privacyStatus": "public" }
                },
                {
                    "id": "PL99999",
                    "snippet": { "title": "System Design" },
                    "contentDetails": { "itemCount": 5 },
                    "status": { "privacyStatus": "unlisted" }
                }
            ]
        }"#;
        let (items, next) = parse_playlists_response(raw).unwrap();
        assert_eq!(next.as_deref(), Some("PAGE_2"));
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].id, "PL12345");
        assert_eq!(items[0].title, "Học Rust Thực Chiến");
        assert_eq!(items[0].item_count, 12);
        assert_eq!(items[0].privacy_status, "public");
        assert_eq!(items[1].id, "PL99999");
    }

    #[test]
    fn build_playlist_item_payload_matches_youtube_v3_schema() {
        let payload = build_playlist_item_payload(" PL_ABC ", " vid_123 ");
        assert_eq!(payload["snippet"]["playlistId"], "PL_ABC");
        assert_eq!(payload["snippet"]["resourceId"]["kind"], "youtube#video");
        assert_eq!(payload["snippet"]["resourceId"]["videoId"], "vid_123");
    }

    #[test]
    fn parse_query_params_decodes_callback() {
        let params = parse_query_params("/oauth2callback?code=4%2F0AfJoh&state=xyz-99");
        assert_eq!(params.get("code").map(String::as_str), Some("4/0AfJoh"));
        assert_eq!(params.get("state").map(String::as_str), Some("xyz-99"));
    }

    #[test]
    fn build_upload_metadata_sets_education_category_and_privacy() {
        let settings = AppSettings {
            default_privacy: VideoPrivacy::Unlisted,
            ..AppSettings::default()
        };
        let ep = Episode {
            index: 3,
            title: "Bài 3: Ownership trong Rust".to_string(),
            description: "Giải thích dễ hiểu về ownership.".to_string(),
            tags: vec!["rust".to_string(), "  ".to_string(), "tutorial".to_string()],
            ..Episode::default()
        };

        let payload = build_upload_metadata(&settings, &ep);
        assert_eq!(payload["snippet"]["categoryId"], "27");
        assert_eq!(payload["status"]["privacyStatus"], "unlisted");
        assert_eq!(payload["snippet"]["tags"], json!(["rust", "tutorial"]));
    }
}
