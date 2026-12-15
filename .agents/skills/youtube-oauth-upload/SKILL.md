---
name: youtube-oauth-upload
description: >-
  Runbook for configuring, debugging, and extending Google OAuth2 Desktop authentication
  and YouTube Data API v3 resumable uploads in src/services/youtube.rs, including token
  refresh, publishAt scheduling, custom thumbnails, and playlist insertion. Use when
  working on YouTube OAuth or upload behavior.
---

# YouTube OAuth2 & Upload Runbook (`src/services/youtube.rs`)

## Current Implementation Overview
- **Loopback Server:** `OAUTH_BIND_ADDR = "127.0.0.1:8765"`, `OAUTH_REDIRECT_URI = "http://127.0.0.1:8765/oauth2callback"` (served via `tiny_http::Server` inside `tokio::task::spawn_blocking`, 180s timeout, CSRF `state` UUID check).
- **Scopes:** `https://www.googleapis.com/auth/youtube.upload` and `https://www.googleapis.com/auth/youtube.readonly`.
- **Auth URL:** `build_oauth_url(client_id, state)` sets `access_type=offline&prompt=consent` so Google returns a `refresh_token`.
- **Upload Flow (`upload_video`):**
  1. Ensures `access_token` is present (or calls `refresh_access_token`).
  2. Builds metadata via `build_upload_metadata(settings, episode)` (caps title at 100 chars, description at 5000 chars, tags at 20, sets `categoryId: "27"` Education, `selfDeclaredMadeForKids: false`).
  3. Initiates Resumable Upload via `POST https://www.googleapis.com/upload/youtube/v3/videos?uploadType=resumable&part=snippet,status`.
  4. On `401 Unauthorized`, refreshes access token once and retries session initiation.
  5. Reads `Location` header and `PUT`s `video/mp4` bytes (600s timeout), returning `(video_id, "https://youtu.be/{video_id}")`.

## Google Cloud Console Setup Checklist
1. Enable **YouTube Data API v3** in Google Cloud Console.
2. Configure **OAuth consent screen** (External -> add your Google account under **Test users** while in Testing mode).
3. Create **OAuth 2.0 Client ID** (Application type: **Desktop app** or **Web application** with Authorized redirect URI `http://127.0.0.1:8765/oauth2callback`).
4. Paste `Client ID` and `Client Secret` into **Cài đặt** (`src/ui/settings.rs`) -> click **Lưu cài đặt** -> click **Kết nối YouTube**.

## Debugging Common Errors
- **Port 8765 in use:** Another instance or process is bound to `127.0.0.1:8765`. Close it or stop stale runs before clicking Connect.
- **`redirect_uri_mismatch`:** Verify `http://127.0.0.1:8765/oauth2callback` matches `OAUTH_REDIRECT_URI` exactly.
- **`access_denied` / `403`:** Account is not listed in OAuth Consent Screen Test Users, or YouTube Data API v3 is not enabled.
- **`refresh_token` missing:** Ensure `prompt=consent&access_type=offline` remains in `build_oauth_url`; if previously authorized, revoke app access at `myaccount.google.com/permissions` and reconnect.
- **`quotaExceeded` (403):** Each `videos.insert` costs ~1600 quota units (default daily quota = 10,000 units ≈ 6 uploads/day). Always test with **Dry Run ON** until ready for live publishing.

## Extending YouTube Features

### 1. Scheduled Publishing (`publishAt`)
- In `build_upload_metadata(settings, episode)`:
  - YouTube requires `status.privacyStatus` to be `"private"` when setting `status.publishAt`.
  - Format `episode.scheduled_date` into RFC 3339 UTC/offset timestamp (e.g. `2026-05-01T12:00:00Z`) and only set `publishAt` when the target timestamp is in the future.

### 2. Custom Thumbnails (`thumbnails.set`)
- After `upload_video` succeeds and returns `video_id`, `POST https://www.googleapis.com/upload/youtube/v3/thumbnails/set?videoId={video_id}&uploadType=media` with `Content-Type: image/png` (or `image/jpeg`, <= 2 MB) and `Authorization: Bearer {access_token}`.
- Note: The YouTube channel must be phone-verified to accept custom thumbnails.

### 3. Adding to a Series Playlist (`playlistItems.insert`)
- Requires scope `https://www.googleapis.com/auth/youtube` (broader than `youtube.upload` — user must re-authorize OAuth after scope change).
- `POST https://www.googleapis.com/youtube/v3/playlistItems?part=snippet` with `snippet.playlistId` and `snippet.resourceId = { "kind": "youtube#video", "videoId": video_id }`.

## Security & Verification
- Never log `access_token`, `refresh_token`, or `client_secret` via `AppLogger`.
- Persist refreshed tokens back to `AppSettings` via `Storage::save_settings` when updating engine OAuth state.
- Run tests and compiler checks:
  ```powershell
  cargo test services::youtube
  cargo check
  ```
