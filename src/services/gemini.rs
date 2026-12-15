use std::path::{Path, PathBuf};
use std::process::Stdio;

use anyhow::{anyhow, Context, Result};
use chrono::{Duration, Local, NaiveDate};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, Command};
use uuid::Uuid;

use crate::logger::AppLogger;
#[cfg(test)]
use crate::models::GeminiBackend;
use crate::models::{
    default_publish_time, normalize_hh_mm, AiSkill, AppSettings, Episode, EpisodeStatus,
    GeminiModelCache, GeminiModelInfo, LogLevel, PlanRequest, SeriesPlan,
};

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x08000000;

const GEMINI_CLI_TIMEOUT_SECS: u64 = 300;
const AGY_PASS1_PRINT_TIMEOUT: &str = "5m";
const AGY_PASS2_PRINT_TIMEOUT: &str = "10m";

const GEMINI_API_BASE: &str = "https://generativelanguage.googleapis.com/v1beta";
const RETRY_BACKOFF_SECS: [u64; 4] = [3, 6, 12, 20];
const MAX_CONTENT_RETRIES: usize = 4;
const MAX_TEST_CONNECTION_RETRIES: usize = 1;

/// Re-exported from `crate::models::SlideSpec` so existing imports remain intact.
pub use crate::models::SlideSpec;

/// Regenerated content outline and SEO metadata for a single episode (leaves narration script untouched).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct EpisodeOutlineResult {
    pub title: String,
    pub description: String,
    #[serde(default)]
    pub tags: Vec<String>,
    pub content_outline: String,
}

/// Complete generated script and visual breakdown for one episode.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct EpisodeScript {
    pub title: String,
    pub description: String,
    #[serde(default)]
    pub tags: Vec<String>,
    pub narration_script: String,
    #[serde(default)]
    pub slides: Vec<SlideSpec>,
}

#[derive(Debug, Deserialize)]
struct RawPlanResponse {
    #[serde(default)]
    series_name: String,
    #[serde(default)]
    episodes: Vec<RawEpisodeItem>,
}

#[derive(Debug, Deserialize)]
struct RawEpisodeItem {
    #[serde(default)]
    index: usize,
    #[serde(default)]
    title: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default)]
    content_outline: String,
    #[serde(default)]
    target_duration_mins: Option<f32>,
}

#[derive(Debug, Deserialize)]
struct RawOutlineResponse {
    #[serde(default)]
    title: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default)]
    content_outline: String,
}

#[derive(Debug, Deserialize)]
struct RawScriptResponse {
    #[serde(default)]
    title: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default)]
    narration_script: String,
    #[serde(default)]
    slides: Vec<SlideSpec>,
}

fn build_http_client() -> Result<Client> {
    Client::builder()
        .timeout(std::time::Duration::from_secs(120))
        .build()
        .context("Failed to create HTTP client for Gemini API")
}

fn resolve_model_name(settings: &AppSettings) -> String {
    let model = settings.gemini_model.trim();
    if model.is_empty() {
        "gemini-2.5-flash".to_string()
    } else {
        model.trim_start_matches("models/").to_string()
    }
}

/// Resolves the optional `--model <model>` argument for Antigravity CLI (`agy`).
/// Returns `None` when the model is blank or `"auto"`, letting `agy` use its default model.
pub fn resolve_cli_model_arg(settings: &AppSettings) -> Option<String> {
    let model = settings.gemini_model.trim().trim_start_matches("models/");
    if model.is_empty() || model.eq_ignore_ascii_case("auto") {
        None
    } else {
        Some(model.to_string())
    }
}

/// Prepends an optional CLI system prompt cleanly ahead of the task prompt.
pub fn prepend_cli_system_prompt(system_prompt: &str, user_prompt: &str) -> String {
    let sys = system_prompt.trim();
    if sys.is_empty() {
        user_prompt.to_string()
    } else {
        format!("{sys}\n\n---\n\n{user_prompt}")
    }
}

/// Serializes a UTF-8 prompt into a single NDJSON `user` event line for
/// `agy --input-format stream-json --output-format stream-json`.
pub fn build_agy_stream_input_line(prompt: &str) -> Result<String> {
    let payload = json!({
        "event": "user",
        "message": {
            "content": prompt,
        }
    });
    let mut line = serde_json::to_string(&payload)
        .context("Không thể serialize NDJSON input cho Antigravity CLI")?;
    line.push('\n');
    Ok(line)
}

/// Builds the headless CLI argument list for Antigravity CLI (`agy`) Pass 1 (JSON metadata generation)
/// with an explicit optional `--model` value.
pub fn build_agy_pass1_args_with_model(model: Option<&str>) -> Vec<String> {
    let mut args = vec![
        "--input-format".to_string(),
        "stream-json".to_string(),
        "--output-format".to_string(),
        "stream-json".to_string(),
        "--disable-slash-commands".to_string(),
        "--print-timeout".to_string(),
        AGY_PASS1_PRINT_TIMEOUT.to_string(),
    ];
    if let Some(m) = model.map(str::trim).filter(|m| !m.is_empty()) {
        args.push("--model".to_string());
        args.push(m.to_string());
    }
    args
}

/// Builds the headless CLI argument list for Antigravity CLI (`agy`) Pass 1 (JSON metadata generation).
pub fn build_agy_pass1_args(settings: &AppSettings) -> Vec<String> {
    let model = resolve_cli_model_arg(settings);
    build_agy_pass1_args_with_model(model.as_deref())
}

/// Builds the headless agentic CLI argument list for Antigravity CLI (`agy`) Pass 2
/// with an explicit optional `--model` value.
pub fn build_agy_pass2_args_with_model(model: Option<&str>, extra_dirs: &[&Path]) -> Vec<String> {
    let mut args = vec![
        "--input-format".to_string(),
        "stream-json".to_string(),
        "--output-format".to_string(),
        "stream-json".to_string(),
        "--disable-slash-commands".to_string(),
        "--mode".to_string(),
        "accept-edits".to_string(),
        "--dangerously-skip-permissions".to_string(),
        "--print-timeout".to_string(),
        AGY_PASS2_PRINT_TIMEOUT.to_string(),
    ];
    for dir in extra_dirs {
        let dir_str = dir.to_string_lossy().trim().to_string();
        if !dir_str.is_empty() {
            args.push("--add-dir".to_string());
            args.push(dir_str);
        }
    }
    if let Some(m) = model.map(str::trim).filter(|m| !m.is_empty()) {
        args.push("--model".to_string());
        args.push(m.to_string());
    }
    args
}

/// Builds the headless agentic CLI argument list for Antigravity CLI (`agy`) Pass 2
/// (reading `ep_XX_metadata.json` and writing `src/AutoEpisodeVideo/GeneratedEpisode.tsx`).
pub fn build_agy_pass2_args(settings: &AppSettings, extra_dirs: &[&Path]) -> Vec<String> {
    let model = resolve_cli_model_arg(settings);
    build_agy_pass2_args_with_model(model.as_deref(), extra_dirs)
}

#[cfg(target_os = "windows")]
fn find_executable_in_dir(dir: &Path, bare_name: &str) -> Option<PathBuf> {
    let lower = bare_name.to_ascii_lowercase();
    let candidates: Vec<String> =
        if lower.ends_with(".exe") || lower.ends_with(".cmd") || lower.ends_with(".bat") {
            vec![bare_name.to_string()]
        } else {
            vec![
                format!("{bare_name}.exe"),
                format!("{bare_name}.cmd"),
                format!("{bare_name}.bat"),
                bare_name.to_string(),
            ]
        };

    for name in candidates {
        let full = dir.join(&name);
        if full.is_file() {
            return Some(full);
        }
    }
    None
}

#[cfg(target_os = "windows")]
fn expand_windows_env_vars(raw: &str) -> String {
    let mut out = raw.to_string();
    for var in [
        "LOCALAPPDATA",
        "APPDATA",
        "USERPROFILE",
        "ProgramFiles",
        "ProgramFiles(x86)",
    ] {
        if let Ok(val) = std::env::var(var) {
            let token_upper = format!("%{}%", var.to_ascii_uppercase());
            let token_exact = format!("%{var}%");
            out = out.replace(&token_exact, &val).replace(&token_upper, &val);
        }
    }
    out
}

#[cfg(target_os = "windows")]
fn read_windows_registry_path_dirs() -> Vec<PathBuf> {
    use std::os::windows::process::CommandExt;

    let mut dirs = Vec::new();
    let reg_keys = [
        r"HKCU\Environment",
        r"HKLM\SYSTEM\CurrentControlSet\Control\Session Manager\Environment",
    ];

    for key in reg_keys {
        let output = std::process::Command::new("reg")
            .args(["query", key, "/v", "Path"])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
        let Ok(out) = output else {
            continue;
        };
        if !out.status.success() {
            continue;
        }
        let text = String::from_utf8_lossy(&out.stdout);
        for line in text.lines() {
            let trimmed = line.trim();
            if trimmed.to_ascii_lowercase().starts_with("path") {
                if let Some(pos) = trimmed.find("REG_") {
                    let after_type = &trimmed[pos..];
                    if let Some(ws) = after_type.find(char::is_whitespace) {
                        let raw_val = after_type[ws..].trim();
                        let expanded = expand_windows_env_vars(raw_val);
                        for entry in expanded.split(';').map(str::trim).filter(|s| !s.is_empty()) {
                            dirs.push(PathBuf::from(entry));
                        }
                    }
                }
            }
        }
    }
    dirs
}

/// Resolves the `agy` CLI executable path.
///
/// On Windows, when `cli_path` is a bare command name (such as `"agy"`), this checks:
/// 1. Current process `PATH`
/// 2. Well-known Antigravity CLI install directories (`%LOCALAPPDATA%\agy\bin`, etc.)
/// 3. Fresh User/Machine Windows Registry `Path` (handles cases where `agy` was installed
///    after the parent process started and inherited an older `PATH`)
///
/// Resolving to the concrete `.exe` path also avoids spawning `cmd /C` on Windows.
pub fn resolve_agy_cli_path(cli_path: &str) -> String {
    let trimmed = cli_path.trim();
    let effective = if trimmed.is_empty() {
        crate::models::DEFAULT_GEMINI_CLI_PATH
    } else {
        trimmed
    };

    let as_path = Path::new(effective);
    if as_path.is_file() || effective.contains('\\') || effective.contains('/') {
        return effective.to_string();
    }

    #[cfg(target_os = "windows")]
    {
        // 1. Search current process PATH
        if let Some(path_os) = std::env::var_os("PATH") {
            for dir in std::env::split_paths(&path_os) {
                if let Some(found) = find_executable_in_dir(&dir, effective) {
                    return found.to_string_lossy().to_string();
                }
            }
        }

        // 2. Search well-known Antigravity CLI install directories directly (zero subprocess overhead)
        let mut known_dirs: Vec<PathBuf> = Vec::new();
        if let Ok(local_app) = std::env::var("LOCALAPPDATA") {
            known_dirs.push(PathBuf::from(&local_app).join("agy").join("bin"));
            known_dirs.push(PathBuf::from(&local_app).join("Antigravity").join("bin"));
        }
        if let Ok(user_profile) = std::env::var("USERPROFILE") {
            known_dirs.push(PathBuf::from(&user_profile).join(".local").join("bin"));
            known_dirs.push(
                PathBuf::from(&user_profile)
                    .join(".antigravity")
                    .join("bin"),
            );
        }
        if let Ok(app_data) = std::env::var("APPDATA") {
            known_dirs.push(PathBuf::from(&app_data).join("npm"));
        }
        known_dirs.push(PathBuf::from(r"C:\Program Files\Antigravity\bin"));

        for dir in known_dirs {
            if let Some(found) = find_executable_in_dir(&dir, effective) {
                return found.to_string_lossy().to_string();
            }
        }

        // 3. Fallback to fresh Windows Registry User/Machine PATH
        for dir in read_windows_registry_path_dirs() {
            if let Some(found) = find_executable_in_dir(&dir, effective) {
                return found.to_string_lossy().to_string();
            }
        }
    }

    effective.to_string()
}

pub fn build_agy_cli_command(cli_path: &str, args: &[String]) -> Command {
    let effective_cli = resolve_agy_cli_path(cli_path);

    #[cfg(target_os = "windows")]
    let mut cmd = {
        let lower = effective_cli.to_ascii_lowercase();
        let mut c = if lower.ends_with(".exe") {
            let mut direct = Command::new(&effective_cli);
            direct.args(args);
            direct
        } else {
            let mut shell = Command::new("cmd");
            shell.arg("/C").arg(&effective_cli).args(args);
            shell
        };
        c.creation_flags(CREATE_NO_WINDOW);
        c
    };

    #[cfg(not(target_os = "windows"))]
    let mut cmd = {
        let mut direct = Command::new(&effective_cli);
        direct.args(args);
        direct
    };

    cmd.env("NO_COLOR", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    cmd
}

fn extract_result_envelope(obj: &serde_json::Map<String, Value>) -> Result<Option<String>> {
    if let Some(status) = obj.get("status").and_then(Value::as_str) {
        let upper = status.trim().to_ascii_uppercase();
        if !upper.is_empty() && upper != "SUCCESS" {
            let err_detail = obj
                .get("error")
                .and_then(|e| {
                    e.as_str()
                        .or_else(|| e.get("message").and_then(Value::as_str))
                })
                .filter(|s| !s.trim().is_empty())
                .unwrap_or("Không có thông báo lỗi chi tiết");
            return Err(anyhow!("Antigravity CLI ({upper}): {err_detail}"));
        }
    }

    if let Some(err_val) = obj.get("error") {
        if !err_val.is_null() {
            let msg = err_val
                .as_str()
                .or_else(|| err_val.get("message").and_then(Value::as_str))
                .unwrap_or("");
            if !msg.trim().is_empty() {
                return Err(anyhow!("Antigravity CLI error: {msg}"));
            }
        }
    }

    if let Some(resp) = obj.get("response").and_then(Value::as_str) {
        if !resp.trim().is_empty() {
            return Ok(Some(resp.to_string()));
        }
    }

    if let Some(structured) = obj.get("structured_output") {
        if !structured.is_null() {
            if let Ok(serialized) = serde_json::to_string(structured) {
                return Ok(Some(serialized));
            }
        }
    }

    if let Some(text) = obj.get("text").and_then(Value::as_str) {
        if !text.trim().is_empty() {
            return Ok(Some(text.to_string()));
        }
    }

    Ok(None)
}

/// Extracts the model text payload from `agy` headless stdout (`stream-json`, `json`, or plain text).
///
/// Handles:
/// - `agy --output-format stream-json` NDJSON (`{"event":"result","result":{"status":"SUCCESS","response":"..."}}`
///   and incremental `{"event":"step_update","step_update":{"text_delta":"..."}}`)
/// - `agy --output-format json` single JSON envelope (`{"status":"SUCCESS","response":"..."}` or `{"text":"..."}`)
/// - Leading non-JSON startup notices printed to stdout before the JSON envelope
/// - Direct raw JSON objects (e.g. `{"series_name": ...}` without an outer CLI wrapper)
/// - Plain text / markdown-fenced fallback when output is not wrapped in a JSON envelope
pub fn extract_gemini_cli_response_text(stdout: &str) -> Result<String> {
    let trimmed = stdout.trim().trim_start_matches('\u{feff}').trim();
    if trimmed.is_empty() {
        return Err(anyhow!("Antigravity CLI (agy) trả về kết quả rỗng."));
    }

    // 1. Try parsing `agy --output-format stream-json` NDJSON event lines first.
    let mut last_result_obj: Option<serde_json::Map<String, Value>> = None;
    let mut streamed_deltas = String::new();
    let mut saw_stream_event = false;

    for line in trimmed.lines() {
        let l = line.trim();
        if !l.starts_with('{') || !l.ends_with('}') {
            continue;
        }
        let Ok(val) = serde_json::from_str::<Value>(l) else {
            continue;
        };
        let Some(obj) = val.as_object() else {
            continue;
        };
        let Some(event_name) = obj.get("event").and_then(Value::as_str) else {
            continue;
        };
        saw_stream_event = true;
        match event_name {
            "result" => {
                if let Some(res_obj) = obj.get("result").and_then(Value::as_object) {
                    last_result_obj = Some(res_obj.clone());
                } else {
                    last_result_obj = Some(obj.clone());
                }
            }
            "step_update" => {
                if let Some(delta) = obj
                    .get("step_update")
                    .and_then(|s| s.get("text_delta"))
                    .and_then(Value::as_str)
                {
                    streamed_deltas.push_str(delta);
                }
            }
            _ => {}
        }
    }

    if let Some(res_obj) = last_result_obj {
        if let Some(text) = extract_result_envelope(&res_obj)? {
            return Ok(text);
        }
        if !streamed_deltas.trim().is_empty() {
            return Ok(streamed_deltas);
        }
        return Err(anyhow!(
            "Antigravity CLI (agy) trả về sự kiện 'result' với nội dung 'response' rỗng."
        ));
    }

    if saw_stream_event && !streamed_deltas.trim().is_empty() {
        return Ok(streamed_deltas);
    }

    // 2. Try parsing a single JSON envelope (`--output-format json`) or raw JSON payload.
    let parsed_candidate: Option<(Value, &str)> = serde_json::from_str::<Value>(trimmed)
        .ok()
        .map(|v| (v, trimmed))
        .or_else(|| {
            // Skip leading notice lines and find a JSON object starting on a line or first '{'
            for (byte_idx, _) in trimmed.match_indices('{') {
                if let Some(end_idx) = trimmed.rfind('}') {
                    if byte_idx < end_idx {
                        let slice = &trimmed[byte_idx..=end_idx];
                        if let Ok(val) = serde_json::from_str::<Value>(slice) {
                            return Some((val, slice));
                        }
                    }
                }
            }
            None
        });

    if let Some((val, raw_slice)) = parsed_candidate {
        if let Some(obj) = val.as_object() {
            if let Some(text) = extract_result_envelope(obj)? {
                return Ok(text);
            }
            // If it explicitly had a blank `response` or `text` field on a CLI envelope, report empty.
            if obj.contains_key("response") || obj.contains_key("status") {
                return Err(anyhow!(
                    "Antigravity CLI (agy) trả về trường 'response' rỗng."
                ));
            }
            // Already a direct JSON payload (no outer CLI envelope)
            return Ok(raw_slice.to_string());
        }
    }

    Ok(trimmed.to_string())
}

/// Returns `true` when Gemini CLI stderr/output indicates a transient capacity, rate-limit,
/// or network error that is safe to retry with backoff.
pub fn is_retryable_cli_error(detail: &str) -> bool {
    let lower = detail.to_ascii_lowercase();
    const TRANSIENT_PATTERNS: &[&str] = &[
        "503",
        "429",
        "500",
        "502",
        "504",
        "overloaded",
        "resource_exhausted",
        "resource exhausted",
        "rate limit",
        "too many requests",
        "temporarily unavailable",
        "service unavailable",
        "econnreset",
        "etimedout",
        "socket hang up",
    ];
    TRANSIENT_PATTERNS.iter().any(|pat| lower.contains(pat))
}

/// Returns `true` when `agy` CLI rejected the requested `--model` flag as unrecognized.
pub fn is_invalid_model_cli_error(detail: &str) -> bool {
    let lower = detail.to_ascii_lowercase();
    lower.contains("invalid model selection")
        || lower.contains("is not recognized as a known model")
}

fn summarize_cli_error_output(stderr: &str, stdout: &str) -> String {
    let stderr_tail: String = stderr
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .rev()
        .take(6)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect::<Vec<_>>()
        .join(" | ");

    let stdout_tail: String = stdout
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .rev()
        .take(4)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect::<Vec<_>>()
        .join(" | ");

    let combined = match (stderr_tail.is_empty(), stdout_tail.is_empty()) {
        (false, true) => stderr_tail,
        (true, false) => stdout_tail,
        (false, false) => format!("{stderr_tail} | stdout: {stdout_tail}"),
        (true, true) => "không có thông báo lỗi chi tiết (stdout và stderr đều rỗng)".to_string(),
    };
    combined.chars().take(480).collect()
}

/// Extracts the most informative failure message when `agy` exits with a non-zero status.
///
/// Prefers structured CLI error envelopes in `stdout` when `stdout` is non-empty, and
/// always falls back to `stderr` + `stdout` tails so `stderr` errors (such as missing binary
/// or auth errors) are never overwritten by `"trả về kết quả rỗng"`.
pub fn extract_cli_failure_detail(stdout: &str, stderr: &str) -> String {
    if !stdout.trim().is_empty() {
        if let Err(err) = extract_gemini_cli_response_text(stdout) {
            return err.to_string();
        }
    }
    summarize_cli_error_output(stderr, stdout)
}

/// A parsed, UI-friendly item extracted from a single `agy --output-format stream-json` NDJSON line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AgyStreamLogItem {
    /// Immediate structured log entry (init, tool call, tool result, error, completion).
    Log { level: LogLevel, message: String },
    /// Incremental thinking/reasoning delta to be coalesced before logging.
    ThinkingDelta(String),
    /// Incremental assistant text delta to be coalesced/throttled before logging.
    TextDelta(String),
}

fn collapse_whitespace(raw: &str) -> String {
    raw.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn redact_secrets_in_snippet(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.split_whitespace().peekable();
    let mut prev_was_bearer = false;

    while let Some(tok) = chars.next() {
        if !out.is_empty() {
            out.push(' ');
        }
        let lower = tok.to_ascii_lowercase();
        if prev_was_bearer {
            out.push_str("[REDACTED]");
            prev_was_bearer = false;
            continue;
        }
        if lower == "bearer" {
            out.push_str(tok);
            prev_was_bearer = true;
            continue;
        }
        if tok.starts_with("AIza") && tok.len() >= 20 {
            out.push_str("[REDACTED_KEY]");
            continue;
        }
        if let Some((k, _)) = tok.split_once('=') {
            let kl = k.to_ascii_lowercase();
            if kl.contains("api_key")
                || kl.contains("apikey")
                || kl.contains("secret")
                || kl.contains("token")
                || kl.contains("password")
            {
                out.push_str(k);
                out.push_str("=[REDACTED]");
                continue;
            }
        }
        out.push_str(tok);
    }
    out
}

fn redact_and_truncate(raw: &str, max_chars: usize) -> String {
    let cleaned = redact_secrets_in_snippet(&collapse_whitespace(raw));
    if cleaned.chars().count() <= max_chars {
        return cleaned;
    }
    let keep = max_chars.saturating_sub(3);
    let prefix: String = cleaned.chars().take(keep).collect();
    format!("{prefix}...")
}

fn extract_tool_target(input: &Value) -> Option<String> {
    if let Some(s) = input.as_str() {
        let trimmed = s.trim();
        if !trimmed.is_empty() {
            if let Ok(parsed) = serde_json::from_str::<Value>(trimmed) {
                if let Some(t) = extract_tool_target(&parsed) {
                    return Some(t);
                }
            }
            return Some(redact_and_truncate(trimmed, 120));
        }
        return None;
    }

    let obj = input.as_object()?;
    const TARGET_KEYS: &[&str] = &[
        "path",
        "Path",
        "file_path",
        "filePath",
        "TargetFile",
        "target_file",
        "AbsolutePath",
        "DirectoryPath",
        "SearchPath",
        "CommandLine",
        "command",
        "cmd",
        "query",
        "Query",
        "pattern",
        "Pattern",
        "url",
        "Url",
        "toolSummary",
        "description",
        "Description",
    ];
    for key in TARGET_KEYS {
        if let Some(val) = obj.get(*key) {
            if let Some(s) = val.as_str() {
                let trimmed = s.trim();
                if !trimmed.is_empty() {
                    return Some(redact_and_truncate(trimmed, 120));
                }
            }
        }
    }
    None
}

fn summarize_tool_call_obj(obj: &serde_json::Map<String, Value>) -> Option<AgyStreamLogItem> {
    let tool_name = obj
        .get("name")
        .or_else(|| obj.get("tool_name"))
        .or_else(|| obj.get("tool"))
        .or_else(|| obj.get("function").and_then(|f| f.get("name")))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("tool");

    let args_val = obj
        .get("input")
        .or_else(|| obj.get("arguments"))
        .or_else(|| obj.get("args"))
        .or_else(|| obj.get("parameters"))
        .or_else(|| obj.get("function").and_then(|f| f.get("arguments")));

    let target = args_val.and_then(extract_tool_target);
    let message = match target {
        Some(t) => format!("[Tool] {tool_name}: {t}"),
        None => format!("[Tool] {tool_name}"),
    };
    Some(AgyStreamLogItem::Log {
        level: LogLevel::Step,
        message,
    })
}

fn extract_text_from_value(val: &Value) -> String {
    match val {
        Value::String(s) => s.clone(),
        Value::Array(items) => items
            .iter()
            .filter_map(|item| {
                item.as_str()
                    .map(str::to_string)
                    .or_else(|| item.get("text").and_then(Value::as_str).map(str::to_string))
                    .or_else(|| {
                        item.get("content")
                            .and_then(Value::as_str)
                            .map(str::to_string)
                    })
            })
            .collect::<Vec<_>>()
            .join(" "),
        Value::Object(map) => map
            .get("message")
            .or_else(|| map.get("error"))
            .or_else(|| map.get("text"))
            .or_else(|| map.get("output"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        _ => String::new(),
    }
}

fn summarize_tool_result_obj(obj: &serde_json::Map<String, Value>) -> Option<AgyStreamLogItem> {
    let is_error = obj
        .get("is_error")
        .and_then(Value::as_bool)
        .unwrap_or(false)
        || obj
            .get("status")
            .and_then(Value::as_str)
            .map(|s| s.eq_ignore_ascii_case("error") || s.eq_ignore_ascii_case("failed"))
            .unwrap_or(false)
        || obj
            .get("error")
            .map(|e| !e.is_null() && !extract_text_from_value(e).trim().is_empty())
            .unwrap_or(false);

    let tool_name = obj
        .get("name")
        .or_else(|| obj.get("tool_name"))
        .or_else(|| obj.get("tool"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let raw_summary = obj
        .get("error")
        .map(extract_text_from_value)
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            obj.get("content")
                .or_else(|| obj.get("output"))
                .or_else(|| obj.get("result"))
                .or_else(|| obj.get("message"))
                .map(extract_text_from_value)
                .filter(|s| !s.trim().is_empty())
        })
        .unwrap_or_default();

    let summary = redact_and_truncate(&raw_summary, 120);
    let prefix = tool_name.map(|n| format!("{n}: ")).unwrap_or_default();

    if is_error {
        let detail = if summary.is_empty() {
            "thất bại".to_string()
        } else {
            summary
        };
        return Some(AgyStreamLogItem::Log {
            level: LogLevel::Warning,
            message: format!("[Tool lỗi] {prefix}{detail}"),
        });
    }

    if summary.is_empty() {
        return None;
    }

    Some(AgyStreamLogItem::Log {
        level: LogLevel::Info,
        message: format!("[Tool xong] {prefix}{summary}"),
    })
}

fn summarize_content_blocks(blocks: &[Value], out: &mut Vec<AgyStreamLogItem>) {
    for block in blocks {
        let Some(b_obj) = block.as_object() else {
            continue;
        };
        let b_type = b_obj.get("type").and_then(Value::as_str).unwrap_or("");
        match b_type {
            "tool_use" | "tool_call" => {
                if let Some(item) = summarize_tool_call_obj(b_obj) {
                    out.push(item);
                }
            }
            "tool_result" => {
                if let Some(item) = summarize_tool_result_obj(b_obj) {
                    out.push(item);
                }
            }
            "thinking" | "thought" => {
                let text = b_obj
                    .get("thinking")
                    .or_else(|| b_obj.get("thought"))
                    .or_else(|| b_obj.get("text"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                if !text.is_empty() {
                    out.push(AgyStreamLogItem::ThinkingDelta(text.to_string()));
                }
            }
            "text" => {
                if let Some(text) = b_obj.get("text").and_then(Value::as_str) {
                    if !text.is_empty() {
                        out.push(AgyStreamLogItem::TextDelta(text.to_string()));
                    }
                }
            }
            _ => {}
        }
    }
}

/// Parses a single `agy --output-format stream-json` NDJSON line into concise,
/// human-readable log items or coalescable thinking/text deltas for the Live Log panel.
pub fn summarize_agy_stream_event(line: &str) -> Vec<AgyStreamLogItem> {
    let trimmed = line.trim();
    if !trimmed.starts_with('{') || !trimmed.ends_with('}') {
        return Vec::new();
    }
    let Ok(val) = serde_json::from_str::<Value>(trimmed) else {
        return Vec::new();
    };
    let Some(obj) = val.as_object() else {
        return Vec::new();
    };

    let kind = obj
        .get("event")
        .or_else(|| obj.get("type"))
        .and_then(Value::as_str)
        .unwrap_or("");

    let mut items = Vec::new();

    match kind {
        "init" | "system" => {
            if kind == "system" {
                let subtype = obj.get("subtype").and_then(Value::as_str).unwrap_or("");
                if subtype != "init" {
                    return items;
                }
            }
            let init_obj = obj.get("init").and_then(Value::as_object).unwrap_or(obj);
            let mut details = Vec::new();
            if let Some(model) = init_obj
                .get("model")
                .or_else(|| obj.get("model"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                details.push(format!("model: {model}"));
            }
            if let Some(mode) = init_obj
                .get("permission_mode")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                details.push(format!("chế độ: {mode}"));
            }
            if let Some(tools) = init_obj.get("tools").and_then(Value::as_array) {
                if !tools.is_empty() {
                    details.push(format!("{} tools", tools.len()));
                }
            }
            let msg = if details.is_empty() {
                "Khởi tạo phiên agy".to_string()
            } else {
                format!("Khởi tạo phiên agy ({})", details.join(", "))
            };
            items.push(AgyStreamLogItem::Log {
                level: LogLevel::Info,
                message: msg,
            });
        }
        "tool_call" | "tool_use" => {
            let payload = obj
                .get("tool_call")
                .or_else(|| obj.get("tool_use"))
                .and_then(Value::as_object)
                .unwrap_or(obj);
            if let Some(item) = summarize_tool_call_obj(payload) {
                items.push(item);
            }
        }
        "tool_result" => {
            let payload = obj
                .get("tool_result")
                .and_then(Value::as_object)
                .unwrap_or(obj);
            if let Some(item) = summarize_tool_result_obj(payload) {
                items.push(item);
            }
        }
        "thought" | "thinking" => {
            let text = obj
                .get("thought")
                .or_else(|| obj.get("thinking"))
                .or_else(|| obj.get("text"))
                .or_else(|| obj.get("delta"))
                .or_else(|| obj.get("content"))
                .map(extract_text_from_value)
                .unwrap_or_default();
            if !text.is_empty() {
                items.push(AgyStreamLogItem::ThinkingDelta(text));
            }
        }
        "step_update" => {
            let step = obj
                .get("step_update")
                .and_then(Value::as_object)
                .unwrap_or(obj);
            let step_type = step
                .get("step_type")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_ascii_lowercase();

            if let Some(tc) = step
                .get("tool_call")
                .or_else(|| step.get("tool_use"))
                .and_then(Value::as_object)
            {
                if let Some(item) = summarize_tool_call_obj(tc) {
                    items.push(item);
                }
            } else if step_type.contains("tool_call") || step_type.contains("tool_use") {
                if let Some(item) = summarize_tool_call_obj(step) {
                    items.push(item);
                }
            } else if let Some(tr) = step.get("tool_result").and_then(Value::as_object) {
                if let Some(item) = summarize_tool_result_obj(tr) {
                    items.push(item);
                }
            } else if step_type.contains("tool_result") {
                if let Some(item) = summarize_tool_result_obj(step) {
                    items.push(item);
                }
            } else if let Some(thought) = step
                .get("thought_delta")
                .or_else(|| step.get("thinking_delta"))
                .or_else(|| step.get("thought"))
                .or_else(|| step.get("thinking"))
                .and_then(Value::as_str)
            {
                if !thought.is_empty() {
                    items.push(AgyStreamLogItem::ThinkingDelta(thought.to_string()));
                }
            } else if (step_type.contains("thought")
                || step_type.contains("thinking")
                || step_type.contains("reasoning"))
                && step
                    .get("text_delta")
                    .or_else(|| step.get("text"))
                    .and_then(Value::as_str)
                    .is_some()
            {
                let text = step
                    .get("text_delta")
                    .or_else(|| step.get("text"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                if !text.is_empty() {
                    items.push(AgyStreamLogItem::ThinkingDelta(text.to_string()));
                }
            } else if let Some(delta) = step.get("text_delta").and_then(Value::as_str) {
                if !delta.is_empty() {
                    items.push(AgyStreamLogItem::TextDelta(delta.to_string()));
                }
            }

            if let Some(err_val) = step.get("error") {
                let err_msg = extract_text_from_value(err_val);
                if !err_msg.trim().is_empty() {
                    items.push(AgyStreamLogItem::Log {
                        level: LogLevel::Error,
                        message: format!("Lỗi agy: {}", redact_and_truncate(&err_msg, 200)),
                    });
                }
            }
        }
        "content_block_delta" => {
            if let Some(delta) = obj.get("delta").and_then(Value::as_object) {
                let d_type = delta.get("type").and_then(Value::as_str).unwrap_or("");
                match d_type {
                    "thinking_delta" => {
                        if let Some(t) = delta.get("thinking").and_then(Value::as_str) {
                            if !t.is_empty() {
                                items.push(AgyStreamLogItem::ThinkingDelta(t.to_string()));
                            }
                        }
                    }
                    "text_delta" => {
                        if let Some(t) = delta.get("text").and_then(Value::as_str) {
                            if !t.is_empty() {
                                items.push(AgyStreamLogItem::TextDelta(t.to_string()));
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        "assistant" | "user" | "message" => {
            if let Some(blocks) = obj
                .get("message")
                .and_then(|m| m.get("content"))
                .and_then(Value::as_array)
                .or_else(|| obj.get("content").and_then(Value::as_array))
            {
                summarize_content_blocks(blocks, &mut items);
            } else if kind == "assistant" {
                if let Some(text) = obj
                    .get("message")
                    .and_then(|m| m.get("content"))
                    .and_then(Value::as_str)
                    .or_else(|| obj.get("content").and_then(Value::as_str))
                {
                    if !text.is_empty() {
                        items.push(AgyStreamLogItem::TextDelta(text.to_string()));
                    }
                }
            }
        }
        "error" => {
            let err_msg = obj
                .get("error")
                .map(extract_text_from_value)
                .filter(|s| !s.trim().is_empty())
                .or_else(|| {
                    obj.get("message")
                        .and_then(Value::as_str)
                        .map(str::to_string)
                })
                .unwrap_or_else(|| "Không rõ nguyên nhân".to_string());
            items.push(AgyStreamLogItem::Log {
                level: LogLevel::Error,
                message: format!("Lỗi agy: {}", redact_and_truncate(&err_msg, 200)),
            });
        }
        "result" => {
            let res = obj.get("result").and_then(Value::as_object).unwrap_or(obj);
            let status_str = res.get("status").and_then(Value::as_str).unwrap_or("");
            let is_err = res
                .get("is_error")
                .and_then(Value::as_bool)
                .unwrap_or(false)
                || (!status_str.trim().is_empty() && !status_str.eq_ignore_ascii_case("SUCCESS"))
                || res
                    .get("error")
                    .map(|e| !e.is_null() && !extract_text_from_value(e).trim().is_empty())
                    .unwrap_or(false);

            if is_err {
                let err_msg = res
                    .get("error")
                    .map(extract_text_from_value)
                    .filter(|s| !s.trim().is_empty())
                    .or_else(|| {
                        res.get("message")
                            .and_then(Value::as_str)
                            .map(str::to_string)
                    })
                    .unwrap_or_else(|| {
                        if status_str.is_empty() {
                            "thất bại".to_string()
                        } else {
                            status_str.to_string()
                        }
                    });
                items.push(AgyStreamLogItem::Log {
                    level: LogLevel::Error,
                    message: format!("Lỗi agy: {}", redact_and_truncate(&err_msg, 200)),
                });
            } else {
                let mut metrics = Vec::new();
                if let Some(turns) = res.get("num_turns").and_then(Value::as_u64) {
                    metrics.push(format!("{turns} lượt"));
                }
                if let Some(ms) = res
                    .get("duration_ms")
                    .or_else(|| res.get("elapsed_ms"))
                    .and_then(Value::as_u64)
                {
                    metrics.push(format!("{:.1}s", ms as f64 / 1000.0));
                }
                let total_tokens = res
                    .get("usage")
                    .and_then(|u| {
                        u.get("total_tokens").and_then(Value::as_u64).or_else(|| {
                            let inp = u.get("input_tokens").and_then(Value::as_u64)?;
                            let out_t = u.get("output_tokens").and_then(Value::as_u64)?;
                            Some(inp + out_t)
                        })
                    })
                    .or_else(|| {
                        res.get("stats")
                            .and_then(|s| s.get("totalTokens"))
                            .and_then(Value::as_u64)
                    });
                if let Some(tokens) = total_tokens {
                    metrics.push(format!("{tokens} tokens"));
                }
                let msg = if metrics.is_empty() {
                    "Hoàn tất agy".to_string()
                } else {
                    format!("Hoàn tất agy ({})", metrics.join(", "))
                };
                items.push(AgyStreamLogItem::Log {
                    level: LogLevel::Success,
                    message: msg,
                });
            }
        }
        _ => {
            if let Some(blocks) = obj
                .get("message")
                .and_then(|m| m.get("content"))
                .and_then(Value::as_array)
            {
                summarize_content_blocks(blocks, &mut items);
            }
        }
    }

    items
}

#[derive(Default)]
struct AgyStreamLogCoalescer {
    thinking_buf: String,
    text_buf: String,
    text_total_chars: usize,
    text_chars_since_log: usize,
}

impl AgyStreamLogCoalescer {
    fn push_line(&mut self, line: &str, stage: &str, logger: &AppLogger) {
        for item in summarize_agy_stream_event(line) {
            match item {
                AgyStreamLogItem::ThinkingDelta(delta) => {
                    self.flush_text(stage, logger);
                    self.thinking_buf.push_str(&delta);
                    self.drain_thinking_ready(stage, logger);
                }
                AgyStreamLogItem::TextDelta(delta) => {
                    self.flush_thinking(stage, logger);
                    let delta_chars = delta.chars().count();
                    self.text_buf.push_str(&delta);
                    self.text_total_chars += delta_chars;
                    self.text_chars_since_log += delta_chars;
                    if self.text_chars_since_log >= 240
                        || (self.text_buf.contains('\n') && self.text_chars_since_log >= 120)
                    {
                        self.flush_text(stage, logger);
                    }
                }
                AgyStreamLogItem::Log { level, message } => {
                    self.flush(stage, logger);
                    logger.log(level, stage, message);
                }
            }
        }
    }

    fn drain_thinking_ready(&mut self, stage: &str, logger: &AppLogger) {
        loop {
            if let Some(nl_pos) = self.thinking_buf.find('\n') {
                let chunk: String = self.thinking_buf.drain(..=nl_pos).collect();
                let snippet = redact_and_truncate(&chunk, 140);
                if !snippet.is_empty() {
                    logger.info(stage, format!("[Suy nghĩ] {snippet}"));
                }
                continue;
            }
            if self.thinking_buf.chars().count() < 120 {
                break;
            }
            let mut split_byte = None;
            let mut last_ws_byte = None;
            for (idx, (byte_pos, ch)) in self.thinking_buf.char_indices().enumerate() {
                if ch.is_whitespace() && idx >= 70 && idx <= 120 {
                    last_ws_byte = Some(byte_pos + ch.len_utf8());
                }
                if idx == 120 {
                    split_byte = Some(last_ws_byte.unwrap_or(byte_pos));
                    break;
                }
            }
            let Some(cut) = split_byte else {
                break;
            };
            let chunk: String = self.thinking_buf.drain(..cut).collect();
            let snippet = redact_and_truncate(&chunk, 140);
            if !snippet.is_empty() {
                logger.info(stage, format!("[Suy nghĩ] {snippet}"));
            }
        }
    }

    fn flush_thinking(&mut self, stage: &str, logger: &AppLogger) {
        if self.thinking_buf.is_empty() {
            return;
        }
        let chunk = std::mem::take(&mut self.thinking_buf);
        let snippet = redact_and_truncate(&chunk, 140);
        if !snippet.is_empty() {
            logger.info(stage, format!("[Suy nghĩ] {snippet}"));
        }
    }

    fn flush_text(&mut self, stage: &str, logger: &AppLogger) {
        if self.text_buf.is_empty() {
            return;
        }
        let chunk = std::mem::take(&mut self.text_buf);
        self.text_chars_since_log = 0;
        let snippet = redact_and_truncate(&chunk, 120);
        if !snippet.is_empty() {
            if self.text_total_chars > 120 {
                logger.info(
                    stage,
                    format!("[Phản hồi] ({} ký tự) {snippet}", self.text_total_chars),
                );
            } else {
                logger.info(stage, format!("[Phản hồi] {snippet}"));
            }
        }
    }

    fn flush(&mut self, stage: &str, logger: &AppLogger) {
        self.flush_thinking(stage, logger);
        self.flush_text(stage, logger);
    }
}

struct AgyStreamOutput {
    status: std::process::ExitStatus,
    stdout: String,
    stderr: String,
}

enum AgyStreamRunError {
    TimedOut,
    Io(std::io::Error),
}

async fn run_agy_child_streaming(
    mut child: Child,
    timeout: std::time::Duration,
    stage: &str,
    logger: &AppLogger,
) -> std::result::Result<AgyStreamOutput, AgyStreamRunError> {
    let stdout_pipe = child.stdout.take();
    let stderr_pipe = child.stderr.take();

    let run_fut = async {
        let stdout_fut = async {
            let mut acc = String::new();
            let mut coalescer = AgyStreamLogCoalescer::default();
            if let Some(pipe) = stdout_pipe {
                let mut lines = BufReader::new(pipe).lines();
                while let Some(line) = lines.next_line().await? {
                    acc.push_str(&line);
                    acc.push('\n');
                    coalescer.push_line(&line, stage, logger);
                }
            }
            coalescer.flush(stage, logger);
            Ok::<String, std::io::Error>(acc)
        };

        let stderr_fut = async {
            let mut acc = String::new();
            if let Some(pipe) = stderr_pipe {
                let mut lines = BufReader::new(pipe).lines();
                while let Some(line) = lines.next_line().await? {
                    acc.push_str(&line);
                    acc.push('\n');
                    let trimmed = line.trim();
                    if !trimmed.is_empty() {
                        logger.warn(stage, redact_and_truncate(trimmed, 200));
                    }
                }
            }
            Ok::<String, std::io::Error>(acc)
        };

        let (stdout_res, stderr_res, status_res) =
            tokio::join!(stdout_fut, stderr_fut, child.wait());
        let stdout = stdout_res?;
        let stderr = stderr_res?;
        let status = status_res?;
        Ok::<AgyStreamOutput, std::io::Error>(AgyStreamOutput {
            status,
            stdout,
            stderr,
        })
    };

    match tokio::time::timeout(timeout, run_fut).await {
        Ok(Ok(output)) => Ok(output),
        Ok(Err(io_err)) => Err(AgyStreamRunError::Io(io_err)),
        Err(_) => {
            let _ = child.kill().await;
            let _ = child.wait().await;
            Err(AgyStreamRunError::TimedOut)
        }
    }
}

async fn call_gemini_cli_json(
    settings: &AppSettings,
    prompt: &str,
    logger: &AppLogger,
    max_retries: usize,
    apply_system_prompt: bool,
) -> Result<String> {
    let cli_path = settings.gemini_cli_path.trim();
    if cli_path.is_empty() {
        return Err(anyhow!(
            "Đường dẫn Antigravity CLI đang để trống. Vui lòng nhập đường dẫn (mặc định 'agy') trong Cài đặt."
        ));
    }

    let final_prompt = if apply_system_prompt {
        prepend_cli_system_prompt(&settings.cli_system_prompt_metadata, prompt)
    } else {
        prompt.to_string()
    };
    let stdin_line = build_agy_stream_input_line(&final_prompt)?;
    let mut selected_model = resolve_cli_model_arg(settings);
    let mut retried_without_model = false;

    for attempt in 0..=max_retries {
        let args = build_agy_pass1_args_with_model(selected_model.as_deref());
        let mut child = build_agy_cli_command(cli_path, &args)
            .spawn()
            .with_context(|| {
                format!(
                    "Không thể khởi chạy Antigravity CLI ('{cli_path}'). Hãy chắc chắn đã cài đặt `agy` và đăng nhập bằng lệnh `agy` trong terminal."
                )
            })?;

        if let Some(mut stdin) = child.stdin.take() {
            stdin
                .write_all(stdin_line.as_bytes())
                .await
                .context("Không thể ghi prompt UTF-8 vào stdin của Antigravity CLI")?;
            let _ = stdin.shutdown().await;
            drop(stdin);
        }

        let output = match run_agy_child_streaming(
            child,
            std::time::Duration::from_secs(GEMINI_CLI_TIMEOUT_SECS),
            "Agy/Pass1",
            logger,
        )
        .await
        {
            Ok(out) => out,
            Err(AgyStreamRunError::Io(err)) => {
                if attempt < max_retries {
                    let delay_secs = compute_retry_delay_secs(attempt, None);
                    logger.warn(
                        "Gemini",
                        format!(
                            "Antigravity CLI gặp lỗi tiến trình ({err}). Tự động thử lại lần {}/{} sau {}s...",
                            attempt + 1,
                            max_retries,
                            delay_secs
                        ),
                    );
                    tokio::time::sleep(std::time::Duration::from_secs(delay_secs)).await;
                    continue;
                }
                return Err(err).context("Lỗi chờ phản hồi từ Antigravity CLI");
            }
            Err(AgyStreamRunError::TimedOut) => {
                if attempt < max_retries {
                    let delay_secs = compute_retry_delay_secs(attempt, None);
                    logger.warn(
                        "Gemini",
                        format!(
                            "Antigravity CLI quá thời gian chờ ({GEMINI_CLI_TIMEOUT_SECS}s). Tự động thử lại lần {}/{} sau {}s...",
                            attempt + 1,
                            max_retries,
                            delay_secs
                        ),
                    );
                    tokio::time::sleep(std::time::Duration::from_secs(delay_secs)).await;
                    continue;
                }
                return Err(anyhow!(
                    "Antigravity CLI hết thời gian chờ sau {GEMINI_CLI_TIMEOUT_SECS} giây."
                ));
            }
        };

        let stdout = output.stdout;
        let stderr = output.stderr;

        if !output.status.success() {
            let detail = extract_cli_failure_detail(&stdout, &stderr);
            if is_invalid_model_cli_error(&detail)
                && selected_model.is_some()
                && !retried_without_model
            {
                let bad_model = selected_model.take().unwrap_or_default();
                retried_without_model = true;
                logger.warn(
                    "Gemini",
                    format!(
                        "Model '{bad_model}' không được Antigravity CLI nhận diện. Tự động thử lại với model mặc định của agy..."
                    ),
                );
                continue;
            }
            if is_retryable_cli_error(&detail) && attempt < max_retries {
                let delay_secs = compute_retry_delay_secs(attempt, None);
                logger.warn(
                    "Gemini",
                    format!(
                        "Antigravity CLI tạm thời bận/quá tải ({detail}). Tự động thử lại lần {}/{} sau {}s...",
                        attempt + 1,
                        max_retries,
                        delay_secs
                    ),
                );
                tokio::time::sleep(std::time::Duration::from_secs(delay_secs)).await;
                continue;
            }
            return Err(anyhow!(
                "Antigravity CLI thất bại (exit code {:?}): {detail}",
                output.status.code()
            ));
        }

        match extract_gemini_cli_response_text(&stdout) {
            Ok(extracted) => return Ok(strip_json_fences(&extracted)),
            Err(err) => {
                let detail = err.to_string();
                if is_retryable_cli_error(&detail) && attempt < max_retries {
                    let delay_secs = compute_retry_delay_secs(attempt, None);
                    logger.warn(
                        "Gemini",
                        format!(
                            "Antigravity CLI trả lỗi tạm thời ({detail}). Tự động thử lại lần {}/{} sau {}s...",
                            attempt + 1,
                            max_retries,
                            delay_secs
                        ),
                    );
                    tokio::time::sleep(std::time::Duration::from_secs(delay_secs)).await;
                    continue;
                }
                return Err(err);
            }
        }
    }

    Err(anyhow!("Antigravity CLI đã hết số lần thử lại."))
}

/// Runs Antigravity CLI (`agy`) in headless agentic mode (Pass 2) inside `working_dir`
/// so it can read `ep_XX_metadata.json` and edit `src/AutoEpisodeVideo/GeneratedEpisode.tsx`.
pub async fn run_agy_cli_agent_task(
    settings: &AppSettings,
    working_dir: &Path,
    extra_dirs: &[&Path],
    prompt: &str,
    timeout_secs: u64,
    logger: &AppLogger,
) -> Result<String> {
    let cli_path = settings.gemini_cli_path.trim();
    if cli_path.is_empty() {
        return Err(anyhow!(
            "Đường dẫn Antigravity CLI đang để trống. Vui lòng nhập đường dẫn (mặc định 'agy') trong Cài đặt."
        ));
    }

    let stdin_line = build_agy_stream_input_line(prompt)?;
    let mut selected_model = resolve_cli_model_arg(settings);
    let mut retried_without_model = false;

    loop {
        let args = build_agy_pass2_args_with_model(selected_model.as_deref(), extra_dirs);

        let mut cmd = build_agy_cli_command(cli_path, &args);
        cmd.current_dir(working_dir);

        let mut child = cmd.spawn().with_context(|| {
            format!("Không thể khởi chạy Antigravity CLI ('{cli_path}') cho Bước 2 Remotion.")
        })?;

        if let Some(mut stdin) = child.stdin.take() {
            stdin
                .write_all(stdin_line.as_bytes())
                .await
                .context("Không thể ghi prompt Bước 2 UTF-8 vào stdin của Antigravity CLI")?;
            let _ = stdin.shutdown().await;
            drop(stdin);
        }

        let output = match run_agy_child_streaming(
            child,
            std::time::Duration::from_secs(timeout_secs.max(60)),
            "Agy/Pass2",
            logger,
        )
        .await
        {
            Ok(out) => out,
            Err(AgyStreamRunError::TimedOut) => {
                return Err(anyhow!(
                    "Antigravity CLI Bước 2 (Remotion) quá thời gian chờ sau {timeout_secs} giây."
                ));
            }
            Err(AgyStreamRunError::Io(err)) => {
                return Err(err).context("Lỗi chờ phản hồi từ Antigravity CLI Bước 2");
            }
        };

        let stdout = output.stdout;
        let stderr = output.stderr;

        if !output.status.success() {
            let detail = extract_cli_failure_detail(&stdout, &stderr);
            if is_invalid_model_cli_error(&detail)
                && selected_model.is_some()
                && !retried_without_model
            {
                let bad_model = selected_model.take().unwrap_or_default();
                retried_without_model = true;
                logger.warn(
                    "Video/AgyPass2",
                    format!(
                        "Model '{bad_model}' không được Antigravity CLI nhận diện ở Bước 2. Tự động thử lại với model mặc định của agy..."
                    ),
                );
                continue;
            }
            return Err(anyhow!(
                "Antigravity CLI Bước 2 thất bại (exit code {:?}): {detail}",
                output.status.code()
            ));
        }

        let summary =
            extract_gemini_cli_response_text(&stdout).unwrap_or_else(|_| stdout.trim().to_string());
        return Ok(summary);
    }
}

async fn probe_gemini_cli_version(cli_path: &str) -> Option<String> {
    let args = vec!["--version".to_string()];
    let mut child = build_agy_cli_command(cli_path, &args).spawn().ok()?;
    drop(child.stdin.take());
    let output = tokio::time::timeout(std::time::Duration::from_secs(10), child.wait_with_output())
        .await
        .ok()?
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let version = String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())?
        .to_string();
    Some(version)
}

async fn test_cli_connection(settings: &AppSettings, logger: &AppLogger) -> Result<String> {
    let cli_path = settings.gemini_cli_path.trim();
    if cli_path.is_empty() {
        return Err(anyhow!(
            "Đường dẫn Antigravity CLI đang để trống. Vui lòng điền đường dẫn (mặc định 'agy') trong Cài đặt."
        ));
    }

    let resolved_cli = resolve_agy_cli_path(cli_path);
    let model_label =
        resolve_cli_model_arg(settings).unwrap_or_else(|| "Mặc định agy CLI (Auto)".to_string());
    logger.step(
        "Gemini",
        format!(
            "Đang kiểm tra kết nối Antigravity CLI ('{resolved_cli}', model: {model_label})..."
        ),
    );

    let version_opt = probe_gemini_cli_version(cli_path).await;
    let ping_prompt = "Chỉ trả về đúng chuỗi JSON: {\"ok\": true}";
    let _resp = call_gemini_cli_json(
        settings,
        ping_prompt,
        logger,
        MAX_TEST_CONNECTION_RETRIES,
        false,
    )
    .await?;

    let version_suffix = version_opt
        .map(|v| format!(" Phiên bản: {v} •"))
        .unwrap_or_default();
    let msg =
        format!("Kết nối Antigravity CLI (agy) thành công!{version_suffix} Model: {model_label}");
    logger.success("Gemini", &msg);
    Ok(msg)
}

/// Strips markdown code fences (```json ... ``` or ``` ... ```) and extracts the
/// outermost JSON object/array if surrounding prose is present.
pub fn strip_json_fences(raw: &str) -> String {
    let trimmed = raw.trim();

    let without_fence = if let Some(rest) = trimmed.strip_prefix("```") {
        let after_lang = rest.find('\n').map(|idx| &rest[idx + 1..]).unwrap_or(rest);
        after_lang
            .trim_end()
            .strip_suffix("```")
            .unwrap_or(after_lang)
            .trim()
    } else {
        trimmed
    };

    if (without_fence.starts_with('{') && without_fence.ends_with('}'))
        || (without_fence.starts_with('[') && without_fence.ends_with(']'))
    {
        return without_fence.to_string();
    }

    if let (Some(start), Some(end)) = (without_fence.find('{'), without_fence.rfind('}')) {
        if start < end {
            return without_fence[start..=end].to_string();
        }
    }

    without_fence.to_string()
}

/// Extracts the concatenated text parts from a Gemini `generateContent` response JSON.
fn extract_gemini_text(response_json: &Value) -> Result<String> {
    if let Some(err) = response_json.get("error") {
        let msg = err
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("Unknown Gemini API error");
        return Err(anyhow!("Gemini API error: {msg}"));
    }

    let candidates = response_json
        .get("candidates")
        .and_then(Value::as_array)
        .ok_or_else(|| anyhow!("Gemini response missing 'candidates' array"))?;

    let first = candidates
        .first()
        .ok_or_else(|| anyhow!("Gemini returned an empty 'candidates' list"))?;

    let parts = first
        .get("content")
        .and_then(|c| c.get("parts"))
        .and_then(Value::as_array)
        .ok_or_else(|| anyhow!("Gemini candidate missing 'content.parts'"))?;

    let mut combined = String::new();
    for part in parts {
        if let Some(text) = part.get("text").and_then(Value::as_str) {
            combined.push_str(text);
        }
    }

    if combined.trim().is_empty() {
        return Err(anyhow!("Gemini returned empty text content"));
    }

    Ok(combined)
}

/// Returns `true` for transient Gemini HTTP status codes that are safe to retry
/// with backoff (`429`, `500`, `502`, `503`, `504`). Client errors such as `400`,
/// `401`, `403`, and `404` return `false` so they fail immediately without wasting quota.
pub fn is_retryable_status(status: reqwest::StatusCode) -> bool {
    matches!(
        status,
        reqwest::StatusCode::TOO_MANY_REQUESTS
            | reqwest::StatusCode::INTERNAL_SERVER_ERROR
            | reqwest::StatusCode::BAD_GATEWAY
            | reqwest::StatusCode::SERVICE_UNAVAILABLE
            | reqwest::StatusCode::GATEWAY_TIMEOUT
    )
}

/// Computes the retry wait duration in seconds for a 0-based retry attempt index.
/// Uses the default `[3, 6, 12, 20]` backoff schedule, and honors a valid integer
/// `Retry-After` header clamped to `1..=60` seconds (taking the larger of the two).
pub fn compute_retry_delay_secs(attempt_index: usize, retry_after_header: Option<&str>) -> u64 {
    let default_delay = RETRY_BACKOFF_SECS
        .get(attempt_index)
        .copied()
        .unwrap_or(*RETRY_BACKOFF_SECS.last().unwrap_or(&20));

    if let Some(raw) = retry_after_header {
        if let Ok(parsed_secs) = raw.trim().parse::<u64>() {
            return default_delay.max(parsed_secs.clamp(1, 60));
        }
    }

    default_delay
}

fn describe_network_error(err: &reqwest::Error) -> &'static str {
    if err.is_timeout() {
        "hết thời gian chờ (timeout)"
    } else if err.is_connect() {
        "không thể kết nối tới máy chủ"
    } else if err.is_body() {
        "lỗi đọc dữ liệu phản hồi"
    } else {
        "lỗi mạng tạm thời"
    }
}

fn extract_http_error_detail(resp_text: &str, max_chars: usize) -> String {
    serde_json::from_str::<Value>(resp_text)
        .ok()
        .and_then(|v| {
            v.get("error")
                .and_then(|e| e.get("message"))
                .and_then(Value::as_str)
                .map(str::to_string)
        })
        .unwrap_or_else(|| resp_text.chars().take(max_chars).collect())
}

async fn call_gemini_json(
    _client: &Client,
    settings: &AppSettings,
    prompt: &str,
    _max_output_tokens: u32,
    logger: &AppLogger,
) -> Result<String> {
    call_gemini_cli_json(settings, prompt, logger, MAX_CONTENT_RETRIES, true).await
}

/// Tests connectivity and CLI validity against Antigravity CLI (`agy`).
pub async fn test_connection(settings: &AppSettings, logger: &AppLogger) -> Result<String> {
    test_cli_connection(settings, logger).await
}

#[allow(dead_code)]
async fn _legacy_call_gemini_rest_json(
    client: &Client,
    settings: &AppSettings,
    prompt: &str,
    max_output_tokens: u32,
    logger: &AppLogger,
) -> Result<String> {

    let api_key = settings.gemini_api_key.trim();
    if api_key.is_empty() {
        return Err(anyhow!(
            "Gemini API key is empty. Please configure it in Settings."
        ));
    }

    let model = resolve_model_name(settings);
    let url = format!(
        "{GEMINI_API_BASE}/models/{model}:generateContent?key={}",
        urlencoding::encode(api_key)
    );

    let body = json!({
        "contents": [
            {
                "role": "user",
                "parts": [
                    { "text": prompt }
                ]
            }
        ],
        "generationConfig": {
            "responseMimeType": "application/json",
            "temperature": 0.7,
            "maxOutputTokens": max_output_tokens
        }
    });

    for attempt in 0..=MAX_CONTENT_RETRIES {
        let resp = match client.post(&url).json(&body).send().await {
            Ok(resp) => resp,
            Err(err) => {
                if attempt < MAX_CONTENT_RETRIES {
                    let delay_secs = compute_retry_delay_secs(attempt, None);
                    logger.warn(
                        "Gemini",
                        format!(
                            "Kết nối Gemini gặp {}. Tự động thử lại lần {}/{} sau {}s...",
                            describe_network_error(&err),
                            attempt + 1,
                            MAX_CONTENT_RETRIES,
                            delay_secs
                        ),
                    );
                    tokio::time::sleep(std::time::Duration::from_secs(delay_secs)).await;
                    continue;
                }
                return Err(err.without_url()).context("Failed to send request to Gemini API");
            }
        };

        let status = resp.status();
        let retry_after = resp
            .headers()
            .get(reqwest::header::RETRY_AFTER)
            .and_then(|v| v.to_str().ok())
            .map(str::to_string);

        let resp_text = match resp.text().await {
            Ok(text) => text,
            Err(err) => {
                if attempt < MAX_CONTENT_RETRIES {
                    let delay_secs = compute_retry_delay_secs(attempt, retry_after.as_deref());
                    logger.warn(
                        "Gemini",
                        format!(
                            "Đọc phản hồi Gemini bị gián đoạn ({}). Tự động thử lại lần {}/{} sau {}s...",
                            describe_network_error(&err),
                            attempt + 1,
                            MAX_CONTENT_RETRIES,
                            delay_secs
                        ),
                    );
                    tokio::time::sleep(std::time::Duration::from_secs(delay_secs)).await;
                    continue;
                }
                return Err(err.without_url()).context("Failed to read Gemini API response body");
            }
        };

        if !status.is_success() {
            if is_retryable_status(status) && attempt < MAX_CONTENT_RETRIES {
                let delay_secs = compute_retry_delay_secs(attempt, retry_after.as_deref());
                let reason = if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
                    "bị giới hạn tần suất"
                } else {
                    "tạm thời quá tải"
                };
                logger.warn(
                    "Gemini",
                    format!(
                        "Gemini {} (HTTP {}). Tự động thử lại lần {}/{} sau {}s...",
                        reason,
                        status.as_u16(),
                        attempt + 1,
                        MAX_CONTENT_RETRIES,
                        delay_secs
                    ),
                );
                tokio::time::sleep(std::time::Duration::from_secs(delay_secs)).await;
                continue;
            }

            let detail = extract_http_error_detail(&resp_text, 300);
            return Err(anyhow!("Gemini HTTP {status}: {detail}"));
        }

        let json_val: Value = serde_json::from_str(&resp_text)
            .context("Failed to parse Gemini HTTP response as JSON")?;
        return extract_gemini_text(&json_val);
    }

    Err(anyhow!("Gemini API request exhausted all retry attempts"))
}

#[allow(dead_code)]
async fn _legacy_test_rest_connection(settings: &AppSettings, logger: &AppLogger) -> Result<String> {
    let api_key = settings.gemini_api_key.trim();
    if api_key.is_empty() {
        return Err(anyhow!(
            "Gemini API key chưa được nhập. Vui lòng điền API key trong Settings."
        ));
    }

    let model = resolve_model_name(settings);
    logger.step(
        "Gemini",
        format!("Đang kiểm tra kết nối tới model '{model}'..."),
    );

    let client = build_http_client()?;
    let url = format!(
        "{GEMINI_API_BASE}/models/{model}?key={}",
        urlencoding::encode(api_key)
    );

    for attempt in 0..=MAX_TEST_CONNECTION_RETRIES {
        let resp = match client.get(&url).send().await {
            Ok(resp) => resp,
            Err(err) => {
                if attempt < MAX_TEST_CONNECTION_RETRIES {
                    let delay_secs = compute_retry_delay_secs(attempt, None);
                    logger.warn(
                        "Gemini",
                        format!(
                            "Kiểm tra kết nối Gemini gặp {}. Tự động thử lại lần {}/{} sau {}s...",
                            describe_network_error(&err),
                            attempt + 1,
                            MAX_TEST_CONNECTION_RETRIES,
                            delay_secs
                        ),
                    );
                    tokio::time::sleep(std::time::Duration::from_secs(delay_secs)).await;
                    continue;
                }
                return Err(err.without_url()).context("Không thể kết nối tới Gemini API");
            }
        };

        let status = resp.status();
        let retry_after = resp
            .headers()
            .get(reqwest::header::RETRY_AFTER)
            .and_then(|v| v.to_str().ok())
            .map(str::to_string);
        let text = resp.text().await.unwrap_or_default();

        if !status.is_success() {
            if is_retryable_status(status) && attempt < MAX_TEST_CONNECTION_RETRIES {
                let delay_secs = compute_retry_delay_secs(attempt, retry_after.as_deref());
                let reason = if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
                    "bị giới hạn tần suất"
                } else {
                    "tạm thời quá tải"
                };
                logger.warn(
                    "Gemini",
                    format!(
                        "Gemini {} (HTTP {}). Tự động thử lại lần {}/{} sau {}s...",
                        reason,
                        status.as_u16(),
                        attempt + 1,
                        MAX_TEST_CONNECTION_RETRIES,
                        delay_secs
                    ),
                );
                tokio::time::sleep(std::time::Duration::from_secs(delay_secs)).await;
                continue;
            }

            let detail = extract_http_error_detail(&text, 240);
            let err_msg = format!("Gemini API trả về lỗi HTTP {status}: {detail}");
            logger.error("Gemini", &err_msg);
            return Err(anyhow!(err_msg));
        }

        let parsed: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
        let display_name = parsed
            .get("displayName")
            .and_then(Value::as_str)
            .unwrap_or(&model);

        let msg = format!("Kết nối Gemini thành công! Model: {display_name} ({model})");
        logger.success("Gemini", &msg);
        return Ok(msg);
    }

    Err(anyhow!("Không thể kết nối tới Gemini API sau khi thử lại"))
}

/// Parses one page of `GET /v1beta/models` response JSON, returning filtered models
/// (supporting `generateContent` with `"models/"` prefix stripped) and optional `nextPageToken`.
pub fn parse_available_models_page(
    response_json: &Value,
) -> Result<(Vec<GeminiModelInfo>, Option<String>)> {
    if let Some(err) = response_json.get("error") {
        let msg = err
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("Unknown Gemini API error");
        return Err(anyhow!("Gemini API error: {msg}"));
    }

    let next_page_token = response_json
        .get("nextPageToken")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    let Some(items) = response_json.get("models").and_then(Value::as_array) else {
        return Ok((Vec::new(), next_page_token));
    };

    let mut parsed = Vec::new();
    for item in items {
        let supports_generate_content = item
            .get("supportedGenerationMethods")
            .and_then(Value::as_array)
            .map(|methods| {
                methods
                    .iter()
                    .filter_map(Value::as_str)
                    .any(|m| m == "generateContent")
            })
            .unwrap_or(false);

        if !supports_generate_content {
            continue;
        }

        let Some(raw_name) = item.get("name").and_then(Value::as_str) else {
            continue;
        };
        let id = raw_name.trim().trim_start_matches("models/").to_string();
        if id.is_empty() {
            continue;
        }

        let display_name = item
            .get("displayName")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(&id)
            .to_string();

        let description = item
            .get("description")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("")
            .to_string();

        parsed.push(GeminiModelInfo {
            id,
            display_name,
            description,
        });
    }

    Ok((parsed, next_page_token))
}

fn model_sort_key(id: &str) -> (u8, std::cmp::Reverse<(u32, u32)>, u8, u8, String) {
    let lower = id.to_ascii_lowercase();
    let family_rank = if lower.starts_with("gemini-") { 0 } else { 1 };

    // Extract major.minor version if present (e.g., gemini-2.5-flash -> (2, 5))
    let mut version = (0u32, 0u32);
    for token in lower.split('-') {
        if let Some((maj, min)) = token.split_once('.') {
            if let (Ok(maj_n), Ok(min_n)) = (maj.parse::<u32>(), min.parse::<u32>()) {
                version = (maj_n, min_n);
                break;
            }
        } else if let Ok(maj_n) = token.parse::<u32>() {
            if maj_n <= 20 {
                version = (maj_n, 0);
                break;
            }
        }
    }

    // Prefer stable over preview/exp/latest experimental aliases
    let stability_rank = if lower.contains("exp") || lower.contains("preview") {
        1
    } else {
        0
    };

    // Order flash -> pro -> other within same version/stability
    let tier_rank = if lower.contains("flash") && !lower.contains("lite") {
        0
    } else if lower.contains("pro") {
        1
    } else if lower.contains("flash-lite") || lower.contains("lite") {
        2
    } else {
        3
    };

    (
        family_rank,
        std::cmp::Reverse(version),
        stability_rank,
        tier_rank,
        lower,
    )
}

pub fn sort_and_dedup_models(mut models: Vec<GeminiModelInfo>) -> Vec<GeminiModelInfo> {
    // Prefer gemini-* models when available so the selector stays clean and relevant.
    let has_gemini = models
        .iter()
        .any(|m| m.id.to_ascii_lowercase().starts_with("gemini-"));
    if has_gemini {
        models.retain(|m| m.id.to_ascii_lowercase().starts_with("gemini-"));
    }

    models.sort_by_key(|m| model_sort_key(&m.id));
    models.dedup_by(|a, b| a.id == b.id);
    models
}

/// Fetches available Gemini models supporting `generateContent` from Google Generative Language API.
pub async fn fetch_available_models(api_key: &str, logger: &AppLogger) -> Result<GeminiModelCache> {
    let key = api_key.trim();
    if key.is_empty() {
        return Err(anyhow!(
            "Gemini API key chưa được nhập. Vui lòng nhập API key trong Settings trước khi tải danh sách model."
        ));
    }

    logger.step("Gemini", "Đang tải danh sách model từ Gemini API...");

    let client = build_http_client()?;
    let mut all_models = Vec::new();
    let mut page_token: Option<String> = None;

    for _page in 0..5 {
        let mut url = format!(
            "{GEMINI_API_BASE}/models?key={}&pageSize=100",
            urlencoding::encode(key)
        );
        if let Some(ref token) = page_token {
            url.push_str("&pageToken=");
            url.push_str(&urlencoding::encode(token));
        }

        let resp = client
            .get(&url)
            .send()
            .await
            .context("Không thể kết nối tới Gemini API để lấy danh sách model")?;

        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();

        if !status.is_success() {
            let detail = serde_json::from_str::<Value>(&text)
                .ok()
                .and_then(|v| {
                    v.get("error")
                        .and_then(|e| e.get("message"))
                        .and_then(Value::as_str)
                        .map(str::to_string)
                })
                .unwrap_or_else(|| text.chars().take(240).collect());
            return Err(anyhow!("Gemini API trả về lỗi HTTP {status}: {detail}"));
        }

        let parsed_json: Value = serde_json::from_str(&text)
            .context("Không thể parse JSON danh sách model từ Gemini API")?;
        let (mut page_models, next_token) = parse_available_models_page(&parsed_json)?;
        all_models.append(&mut page_models);

        match next_token {
            Some(tok) => page_token = Some(tok),
            None => break,
        }
    }

    let sorted = sort_and_dedup_models(all_models);
    if sorted.is_empty() {
        return Err(anyhow!(
            "Không tìm thấy model Gemini nào hỗ trợ generateContent từ API."
        ));
    }

    let cache = GeminiModelCache {
        models: sorted,
        fetched_at: Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
    };

    logger.success(
        "Gemini",
        format!(
            "Đã tải thành công {} model Gemini từ API.",
            cache.models.len()
        ),
    );

    Ok(cache)
}

/// Selects enabled skills matching the requested stage (`for_planning`: true -> Planning/Both,
/// false -> Scripting/Both) and formats them into a structured prompt block for Gemini.
pub fn format_active_skills_prompt(skills: &[AiSkill], for_planning: bool) -> String {
    let active: Vec<&AiSkill> = skills
        .iter()
        .filter(|s| {
            s.enabled
                && !s.content.trim().is_empty()
                && if for_planning {
                    s.scope.applies_to_planning()
                } else {
                    s.scope.applies_to_scripting()
                }
        })
        .collect();

    if active.is_empty() {
        return String::new();
    }

    let mut out = String::from(
        "\n=== ACTIVE AI SKILLS (FOLLOW STRICTLY) ===\nApply the following external AI skill instructions and quality guidelines strictly while still obeying the required JSON output schema.\n",
    );

    for (idx, skill) in active.iter().enumerate() {
        let name = if skill.name.trim().is_empty() {
            "Unnamed Skill"
        } else {
            skill.name.trim()
        };
        out.push_str(&format!("\n--- Skill {}: {} ---\n", idx + 1, name));
        if !skill.description.trim().is_empty() {
            out.push_str(&format!("Summary: {}\n", skill.description.trim()));
        }
        out.push_str(skill.content.trim());
        out.push('\n');
    }

    out.push_str("\n=== END ACTIVE AI SKILLS ===\n");
    out
}

fn active_skill_names(skills: &[AiSkill], for_planning: bool) -> Vec<String> {
    skills
        .iter()
        .filter(|s| {
            s.enabled
                && !s.content.trim().is_empty()
                && if for_planning {
                    s.scope.applies_to_planning()
                } else {
                    s.scope.applies_to_scripting()
                }
        })
        .map(|s| {
            if s.name.trim().is_empty() {
                "Unnamed Skill".to_string()
            } else {
                s.name.trim().to_string()
            }
        })
        .collect()
}

/// Generates a complete multi-episode `SeriesPlan` using Gemini structured JSON output.
pub async fn generate_series_plan(
    settings: &AppSettings,
    request: &PlanRequest,
    skills: &[AiSkill],
    logger: &AppLogger,
) -> Result<SeriesPlan> {
    if request.topic.trim().is_empty() {
        return Err(anyhow!("Chủ đề series không được để trống."));
    }

    let target_count = request.min_episodes.max(1);
    let min_dur = request
        .min_duration_mins
        .min(request.max_duration_mins)
        .max(1);
    let max_dur = request.max_duration_mins.max(min_dur);
    let ep_per_day = request.episodes_per_day.max(1);
    let language = if request.language.trim().is_empty() {
        "Vietnamese"
    } else {
        request.language.trim()
    };

    let skills_prompt = format_active_skills_prompt(skills, true);
    let applied_skills = active_skill_names(skills, true);
    if !applied_skills.is_empty() {
        logger.info(
            "Gemini",
            format!(
                "Áp dụng {} AI Skill cho lập kế hoạch: {}",
                applied_skills.len(),
                applied_skills.join(", ")
            ),
        );
    }

    logger.step(
        "Gemini",
        format!(
            "Đang tạo kế hoạch {} tập cho chủ đề '{}' (ngôn ngữ: {}, {}-{} phút/tập)...",
            target_count, request.topic, language, min_dur, max_dur
        ),
    );

    let client = build_http_client()?;
    let prompt = build_plan_prompt(
        request,
        1,
        target_count,
        min_dur,
        max_dur,
        language,
        &[],
        &skills_prompt,
    );
    let raw_text = call_gemini_json(&client, settings, &prompt, 16384, logger).await?;

    let mut plan = parse_series_plan_response(&raw_text, request)?;
    logger.info(
        "Gemini",
        format!(
            "Đã nhận {} / {} tập từ lần gọi đầu tiên.",
            plan.episodes.len(),
            target_count
        ),
    );

    // If Gemini returned fewer episodes than requested, run up to 2 continuation batches.
    let mut batch_attempt = 0;
    while plan.episodes.len() < target_count && batch_attempt < 2 {
        batch_attempt += 1;
        let start_idx = plan.episodes.len() + 1;
        let remaining = target_count - plan.episodes.len();
        logger.step(
            "Gemini",
            format!(
                "Đang tạo bổ sung {} tập tiếp theo (từ tập #{})...",
                remaining, start_idx
            ),
        );

        let existing_titles: Vec<String> = plan
            .episodes
            .iter()
            .map(|e| format!("#{}: {}", e.index, e.title))
            .collect();
        let cont_prompt = build_plan_prompt(
            request,
            start_idx,
            remaining,
            min_dur,
            max_dur,
            language,
            &existing_titles,
            &skills_prompt,
        );

        match call_gemini_json(&client, settings, &cont_prompt, 16384, logger).await {
            Ok(cont_raw) => match parse_series_plan_response(&cont_raw, request) {
                Ok(cont_plan) => {
                    if cont_plan.episodes.is_empty() {
                        break;
                    }
                    for ep in cont_plan.episodes {
                        if plan.episodes.len() >= target_count {
                            break;
                        }
                        plan.episodes.push(ep);
                    }
                }
                Err(err) => {
                    logger.warn(
                        "Gemini",
                        format!("Không thể parse batch bổ sung #{batch_attempt}: {err}"),
                    );
                    break;
                }
            },
            Err(err) => {
                logger.warn(
                    "Gemini",
                    format!("Gọi batch bổ sung #{batch_attempt} thất bại: {err}"),
                );
                break;
            }
        }
    }

    // Normalize indices, scheduled dates, and default publish time cleanly across the full series.
    let base_date = resolve_plan_start_date(&request.start_date);
    let default_time =
        normalize_hh_mm(&request.default_publish_time).unwrap_or_else(default_publish_time);
    plan.request.start_date = base_date.format("%Y-%m-%d").to_string();
    plan.request.default_publish_time = default_time.clone();
    for (i, ep) in plan.episodes.iter_mut().enumerate() {
        ep.index = i + 1;
        let day_offset = (i as i64) / (ep_per_day as i64);
        ep.scheduled_date = (base_date + Duration::days(day_offset))
            .format("%Y-%m-%d")
            .to_string();
        ep.scheduled_time = default_time.clone();
        ep.target_duration_mins = ep
            .target_duration_mins
            .clamp(min_dur as f32, max_dur as f32);
    }

    logger.success(
        "Gemini",
        format!(
            "Hoàn tất tạo kế hoạch '{}' với {} tập.",
            plan.name,
            plan.episodes.len()
        ),
    );

    Ok(plan)
}

fn build_plan_prompt(
    request: &PlanRequest,
    start_index: usize,
    count: usize,
    min_dur: u32,
    max_dur: u32,
    language: &str,
    existing_titles: &[String],
    skills_prompt: &str,
) -> String {
    let extra = if request.extra_instructions.trim().is_empty() {
        String::new()
    } else {
        format!(
            "\nAdditional user instructions:\n{}\n",
            request.extra_instructions.trim()
        )
    };

    let continuation_note = if existing_titles.is_empty() {
        String::new()
    } else {
        format!(
            "\nThis is a continuation batch. Do NOT repeat any of these already-planned episodes:\n{}\nStart numbering from index {}.\n",
            existing_titles.join("\n"),
            start_index
        )
    };

    format!(
        r#"You are an expert YouTube content strategist and educator.
Create a structured, progressive YouTube series plan in {language} for the topic:
"{topic}"

Requirements:
- Generate EXACTLY {count} episodes (starting at index {start_index}).
- Each episode targets {min_dur} to {max_dur} minutes of concise, high-value teaching.
- Publishing cadence: {ep_per_day} episode(s) per day.
- Each episode MUST have:
  1. "index": integer starting at {start_index}
  2. "title": compelling, SEO-friendly YouTube title (max 85 characters) in {language}
  3. "description": engaging YouTube description (2-4 sentences + call to action) in {language}
  4. "tags": array of 5-8 relevant SEO tags
  5. "content_outline": detailed bullet-point outline of key concepts, sections, and concrete examples/code to cover in the video
  6. "target_duration_mins": float between {min_dur}.0 and {max_dur}.0
{extra}{skills_prompt}{continuation_note}
Return ONLY valid JSON matching this exact schema:
{{
  "series_name": "Compelling series name in {language}",
  "episodes": [
    {{
      "index": {start_index},
      "title": "...",
      "description": "...",
      "tags": ["tag1", "tag2"],
      "content_outline": "- Hook: ...\n- Section 1: ...\n- Example: ...\n- Recap: ...",
      "target_duration_mins": {mid_dur:.1}
    }}
  ]
}}"#,
        language = language,
        topic = request.topic.trim(),
        count = count,
        start_index = start_index,
        min_dur = min_dur,
        max_dur = max_dur,
        ep_per_day = request.episodes_per_day.max(1),
        extra = extra,
        skills_prompt = skills_prompt,
        continuation_note = continuation_note,
        mid_dur = (min_dur as f32 + max_dur as f32) / 2.0,
    )
}

/// Resolves the starting date for a series plan from `PlanRequest::start_date` (`YYYY-MM-DD`),
/// falling back to `Local::now().date_naive()` when blank or invalid.
pub fn resolve_plan_start_date(raw_start_date: &str) -> NaiveDate {
    NaiveDate::parse_from_str(raw_start_date.trim(), "%Y-%m-%d")
        .unwrap_or_else(|_| Local::now().date_naive())
}

/// Parses a raw Gemini JSON response (with or without markdown fences) into a `SeriesPlan`.
pub fn parse_series_plan_response(raw: &str, request: &PlanRequest) -> Result<SeriesPlan> {
    let cleaned = strip_json_fences(raw);
    let parsed: RawPlanResponse = serde_json::from_str(&cleaned).with_context(|| {
        format!(
            "Failed to deserialize Gemini plan JSON. Preview: {}",
            cleaned.chars().take(240).collect::<String>()
        )
    })?;

    let min_dur = request
        .min_duration_mins
        .min(request.max_duration_mins)
        .max(1) as f32;
    let max_dur = request
        .max_duration_mins
        .max(request.min_duration_mins)
        .max(1) as f32;
    let default_dur = (min_dur + max_dur) / 2.0;
    let ep_per_day = request.episodes_per_day.max(1) as i64;
    let base_date = resolve_plan_start_date(&request.start_date);
    let default_time =
        normalize_hh_mm(&request.default_publish_time).unwrap_or_else(default_publish_time);

    let series_name = if parsed.series_name.trim().is_empty() {
        format!("Series: {}", request.topic.trim())
    } else {
        parsed.series_name.trim().to_string()
    };

    let mut episodes = Vec::with_capacity(parsed.episodes.len());
    for (i, item) in parsed.episodes.into_iter().enumerate() {
        let index = if item.index > 0 { item.index } else { i + 1 };
        let title = if item.title.trim().is_empty() {
            format!("Episode {}: {}", index, request.topic.trim())
        } else {
            item.title.trim().to_string()
        };
        let description = if item.description.trim().is_empty() {
            format!(
                "Video hướng dẫn về {} - Tập {}.",
                request.topic.trim(),
                index
            )
        } else {
            item.description.trim().to_string()
        };
        let content_outline = if item.content_outline.trim().is_empty() {
            format!("Giới thiệu và thực hành chủ đề {}", title)
        } else {
            item.content_outline.trim().to_string()
        };
        let tags: Vec<String> = item
            .tags
            .into_iter()
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty())
            .collect();

        let target_duration_mins = item
            .target_duration_mins
            .unwrap_or(default_dur)
            .clamp(min_dur, max_dur);

        let day_offset = (i as i64) / ep_per_day;
        let scheduled_date = (base_date + Duration::days(day_offset))
            .format("%Y-%m-%d")
            .to_string();

        episodes.push(Episode {
            id: Uuid::new_v4().to_string(),
            index,
            title,
            description,
            tags,
            content_outline,
            narration_script: String::new(),
            slides: Vec::new(),
            target_duration_mins,
            scheduled_date,
            scheduled_time: default_time.clone(),
            status: EpisodeStatus::Planned,
            video_path: None,
            thumbnail_path: None,
            youtube_video_id: None,
            youtube_url: None,
            published_at: None,
            error_message: None,
            ..Episode::default()
        });
    }

    if episodes.is_empty() {
        return Err(anyhow!("Gemini trả về danh sách episodes rỗng."));
    }

    let mut normalized_request = request.clone();
    normalized_request.start_date = base_date.format("%Y-%m-%d").to_string();
    normalized_request.default_publish_time = default_time;

    Ok(SeriesPlan {
        id: Uuid::new_v4().to_string(),
        name: series_name,
        request: normalized_request,
        created_at: Local::now().to_rfc3339(),
        episodes,
        is_active: true,
        youtube_playlist_id: None,
    })
}

/// Regenerates a richer structured content outline and refined SEO metadata (title/description/tags)
/// for a single episode without touching its `narration_script` or `slides`.
pub async fn generate_episode_outline(
    settings: &AppSettings,
    plan: &SeriesPlan,
    episode: &Episode,
    skills: &[AiSkill],
    logger: &AppLogger,
) -> Result<EpisodeOutlineResult> {
    let language = if plan.request.language.trim().is_empty() {
        "Vietnamese"
    } else {
        plan.request.language.trim()
    };

    let skills_prompt = format_active_skills_prompt(skills, true);
    let applied_skills = active_skill_names(skills, true);
    if !applied_skills.is_empty() {
        logger.info(
            "Gemini",
            format!(
                "Áp dụng {} AI Skill cho dàn ý nội dung: {}",
                applied_skills.len(),
                applied_skills.join(", ")
            ),
        );
    }

    logger.step(
        "Gemini",
        format!(
            "Đang sinh lại nội dung (Content Outline) cho Tập #{:02}: '{}'...",
            episode.index, episode.title
        ),
    );

    let extra = if plan.request.extra_instructions.trim().is_empty() {
        String::new()
    } else {
        format!(
            "\nSeries extra instructions:\n{}\n",
            plan.request.extra_instructions.trim()
        )
    };

    let prompt = format!(
        r#"You are an expert YouTube content strategist and educator.
Rewrite and enrich the structured content outline and SEO metadata in {language} for Episode #{ep_index} of the series "{series_name}" (topic: "{topic}").

Current episode info:
- Title: {title}
- Target duration: {dur:.1} minutes
- Existing description: {description}
- Existing tags: {tags}
- Existing content outline:
{outline}
{extra}{skills_prompt}
Requirements:
1. "title": compelling, clickable, SEO-friendly YouTube title (max 85 characters) in {language}
2. "description": engaging YouTube description (2-4 sentences + call to action) in {language}
3. "tags": array of 6-10 relevant SEO tags
4. "content_outline": rich, well-structured bullet-point outline in {language} covering Hook, core sections, concrete examples/code/comparisons, and Recap/CTA tailored to {dur:.1} minutes.

Return ONLY valid JSON matching this exact schema:
{{
  "title": "...",
  "description": "...",
  "tags": ["tag1", "tag2"],
  "content_outline": "- Hook: ...\n- Section 1: ...\n- Example: ...\n- Recap: ..."
}}"#,
        language = language,
        ep_index = episode.index,
        series_name = plan.name,
        topic = plan.request.topic.trim(),
        title = episode.title,
        dur = episode.target_duration_mins,
        description = episode.description,
        tags = episode.tags.join(", "),
        outline = episode.content_outline,
        extra = extra,
        skills_prompt = skills_prompt,
    );

    let client = build_http_client()?;
    let raw_text = call_gemini_json(&client, settings, &prompt, 4096, logger).await?;
    let result = parse_episode_outline_response(&raw_text, episode)?;

    logger.success(
        "Gemini",
        format!(
            "Đã sinh lại nội dung (Content Outline) Tập #{:02} ({} ký tự).",
            episode.index,
            result.content_outline.chars().count()
        ),
    );

    Ok(result)
}

/// Parses a raw Gemini episode outline JSON response (with or without markdown fences).
pub fn parse_episode_outline_response(
    raw: &str,
    episode: &Episode,
) -> Result<EpisodeOutlineResult> {
    let cleaned = strip_json_fences(raw);
    let parsed: RawOutlineResponse = serde_json::from_str(&cleaned).with_context(|| {
        format!(
            "Failed to deserialize Gemini episode outline JSON. Preview: {}",
            cleaned.chars().take(240).collect::<String>()
        )
    })?;

    let title = if parsed.title.trim().is_empty() {
        episode.title.clone()
    } else {
        parsed.title.trim().to_string()
    };

    let description = if parsed.description.trim().is_empty() {
        episode.description.clone()
    } else {
        parsed.description.trim().to_string()
    };

    let tags: Vec<String> = parsed
        .tags
        .into_iter()
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
        .collect();
    let tags = if tags.is_empty() {
        episode.tags.clone()
    } else {
        tags
    };

    let content_outline = if parsed.content_outline.trim().is_empty() {
        episode.content_outline.clone()
    } else {
        parsed.content_outline.trim().to_string()
    };

    Ok(EpisodeOutlineResult {
        title,
        description,
        tags,
        content_outline,
    })
}

/// Generates a deterministic local sample outline for Dry Run mode when no Gemini AI is configured.
pub fn build_sample_episode_outline(plan: &SeriesPlan, episode: &Episode) -> EpisodeOutlineResult {
    let title = if episode.title.trim().is_empty() {
        format!("Tập {}: {}", episode.index, plan.name)
    } else {
        episode.title.clone()
    };

    let description = if episode.description.trim().is_empty() {
        format!(
            "Tổng quan chi tiết và ví dụ thực tế cho Tập #{:02} trong series {}.",
            episode.index, plan.name
        )
    } else {
        episode.description.clone()
    };

    let tags = if episode.tags.is_empty() {
        vec![
            "tutorial".to_string(),
            "education".to_string(),
            "auto-youtube-studio".to_string(),
        ]
    } else {
        episode.tags.clone()
    };

    let content_outline = format!(
        "- Hook: Mở đầu trực diện về chủ đề \"{title}\" và vấn đề thực tế cần giải quyết.\n\
         - Phần 1: Giải thích khái niệm cốt lõi và kiến trúc nền tảng ({:.1} phút).\n\
         - Phần 2: Phân tích ví dụ minh họa từng bước cùng lưu ý quan trọng.\n\
         - Tổng kết: Điểm lại bài học chính và gợi mở tập tiếp theo trong series {}.",
        episode.target_duration_mins, plan.name
    );

    EpisodeOutlineResult {
        title,
        description,
        tags,
        content_outline,
    }
}

/// Returns the recommended `(min_slides, max_slides)` range for an episode duration
/// targeting ~10–12 fast kinetic micro-scenes per minute (3–7s per scene, 1–2 spoken sentences each)
/// so visuals stay continuously synced with narration without static screens.
///
/// - `3.0` minutes -> `(27, 36)` (target ~31 micro-scenes)
/// - `4.0` minutes -> `(36, 48)` (target ~42 micro-scenes)
/// - `5.0` minutes -> `(45, 60)` (target ~52 micro-scenes)
/// - Shorter videos clamp to at least `8` micro-scenes
/// - Longer videos clamp to at most `96` micro-scenes so JSON stays valid and well-structured
pub fn recommended_slide_count_range(target_duration_mins: f32) -> (usize, usize) {
    let dur = if target_duration_mins.is_finite() && target_duration_mins > 0.0 {
        target_duration_mins
    } else {
        4.0
    };
    let min_slides = ((dur * 9.0).round() as isize).clamp(8, 80) as usize;
    let max_slides = ((dur * 12.0).round() as isize).clamp(min_slides as isize + 4, 96) as usize;
    (min_slides, max_slides)
}

/// Expands an episode's outline into a full narration script, slide deck, and refined SEO metadata.
pub async fn generate_episode_script(
    settings: &AppSettings,
    plan: &SeriesPlan,
    episode: &Episode,
    skills: &[AiSkill],
    logger: &AppLogger,
) -> Result<EpisodeScript> {
    let language = if plan.request.language.trim().is_empty() {
        "Vietnamese"
    } else {
        plan.request.language.trim()
    };

    let target_words = ((episode.target_duration_mins.max(1.0) * 145.0) as u32).clamp(250, 2000);
    let (min_slides, max_slides) = recommended_slide_count_range(episode.target_duration_mins);
    let target_slides = ((min_slides + max_slides) / 2).clamp(min_slides, max_slides);

    let skills_prompt = format_active_skills_prompt(skills, false);
    let applied_skills = active_skill_names(skills, false);
    if !applied_skills.is_empty() {
        logger.info(
            "Gemini",
            format!(
                "Áp dụng {} AI Skill cho kịch bản & video: {}",
                applied_skills.len(),
                applied_skills.join(", ")
            ),
        );
    }

    logger.step(
        "Gemini",
        format!(
            "Đang viết kịch bản & {}..{} micro-scenes (mục tiêu {} scenes) cho Tập #{}: '{}' (~{} từ)...",
            min_slides, max_slides, target_slides, episode.index, episode.title, target_words
        ),
    );

    let prompt = format!(
        r#"You are a professional YouTube scriptwriter and educator.
Write a complete spoken narration script and fast kinetic visual micro-scene deck in {language} for Episode #{ep_index} of the series "{series_name}".

Episode info:
- Title: {title}
- Target duration: {dur:.1} minutes (~{words} spoken words)
- Content outline:
{outline}
- Existing description: {description}

Requirements:
1. "title": refined, clickable SEO YouTube title (max 90 chars) in {language}
2. "description": rich YouTube description with summary and call-to-action in {language}
3. "tags": 6-10 relevant SEO tags
4. "slides": {min_slides} to {max_slides} fast Sentence-Synced Kinetic Micro-Scenes (aim for {target_slides} micro-scenes, ~10-14 scenes/minute so visuals switch every 3-7 seconds with ZERO static screens). Vary visual structures across consecutive micro-scenes (e.g., split comparisons with "vs", step-by-step architecture/pipeline flows, concrete metrics/numbers, annotated code/terminal snippets, checklists, kinetic callouts) so every cut feels alive. EVERY micro-scene MUST have:
   - "heading": concise visual scene title (max 48 chars, no "Slide 1:" prefix)
   - "bullets": 2-4 ultra-concise visual labels (<= 6 words per bullet, punchy diagram/node/metric keywords rather than sentences)
   - "code_snippet": optional short code or terminal/compiler output block (max 6 lines, or null if not applicable; include on key technical micro-scenes where helpful)
   - "narration": REQUIRED — exactly 1-2 short spoken sentences (~15-35 words, ~3-7 seconds when spoken) in {language} for THIS specific micro-scene, directly matching its heading, bullets, and code_snippet with smooth natural transitions from the previous micro-scene to the next. This is the clean display & `.srt` subtitle text: **keep proper original English spelling for technical terms, symbols, and numbers** (e.g., `C++`, `Rust`, `Cache`, `Queue`, `Mutex`, `SQL`, `Thread`, `500.000đ`). Plain text ONLY (no stage directions, no markdown symbols like **, #, or backticks, no URLs). Across all micro-scenes, the combined narration must total ~{words} spoken words (~{dur:.1} minutes).
   - "tts_narration": REQUIRED — the parallel TTS pronunciation version of THIS micro-scene's "narration", optimized specifically for a Vietnamese local TTS voice engine (used ONLY for audio synthesis, NEVER displayed on screen or in subtitles). Convert symbols/numbers to spoken Vietnamese words, transliterate English technical terms into natural Vietnamese phonetics matching active pronunciation skills (e.g., `C++` -> `Xi cộng cộng`, `Rust` -> `Rớt`, `Cache` -> `Két`, `SQL` -> `Ét qui eo`, `->` -> `trỏ tới`), and add natural commas for breathing pauses. Plain spoken text ONLY (zero markdown, zero brackets/stage directions, zero URLs). Must match the exact same meaning and sentence count as "narration".
5. "narration_script": the full continuous spoken narration in {language} formed by concatenating every micro-scene's clean display "narration" in order (separated by a single space).
{skills_prompt}
Return ONLY valid JSON matching this schema:
{{
  "title": "...",
  "description": "...",
  "tags": ["..."],
  "narration_script": "...",
  "slides": [
    {{
      "heading": "...",
      "bullets": ["...", "..."],
      "code_snippet": null,
      "narration": "...",
      "tts_narration": "..."
    }}
  ]
}}"#,
        language = language,
        ep_index = episode.index,
        series_name = plan.name,
        title = episode.title,
        dur = episode.target_duration_mins,
        words = target_words,
        min_slides = min_slides,
        max_slides = max_slides,
        target_slides = target_slides,
        outline = episode.content_outline,
        description = episode.description,
        skills_prompt = skills_prompt,
    );

    let client = build_http_client()?;
    let raw_text = call_gemini_json(&client, settings, &prompt, 16384, logger).await?;
    let script = parse_episode_script_response(&raw_text, episode)?;

    logger.success(
        "Gemini",
        format!(
            "Đã tạo kịch bản Tập #{} ({} ký tự, {} slides).",
            episode.index,
            script.narration_script.chars().count(),
            script.slides.len()
        ),
    );

    Ok(script)
}

/// Parses a raw Gemini script JSON response (with or without markdown fences).
pub fn parse_episode_script_response(raw: &str, episode: &Episode) -> Result<EpisodeScript> {
    let cleaned = strip_json_fences(raw);
    let parsed: RawScriptResponse = serde_json::from_str(&cleaned).with_context(|| {
        format!(
            "Failed to deserialize Gemini episode script JSON. Preview: {}",
            cleaned.chars().take(240).collect::<String>()
        )
    })?;

    let title = if parsed.title.trim().is_empty() {
        episode.title.clone()
    } else {
        parsed.title.trim().to_string()
    };

    let description = if parsed.description.trim().is_empty() {
        episode.description.clone()
    } else {
        parsed.description.trim().to_string()
    };

    let tags = if parsed.tags.is_empty() {
        episode.tags.clone()
    } else {
        parsed
            .tags
            .into_iter()
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty())
            .collect()
    };

    let slides = if parsed.slides.is_empty() {
        default_slides_from_episode(&title, &episode.content_outline, &description)
    } else {
        parsed
            .slides
            .into_iter()
            .map(|mut s| {
                s.narration = s.narration.trim().to_string();
                s.tts_narration = s.tts_narration.trim().to_string();
                if s.narration.is_empty() && !s.tts_narration.is_empty() {
                    s.narration = s.tts_narration.clone();
                }
                s
            })
            .collect()
    };

    let has_per_slide_narration = slides.iter().any(|s| !s.narration.is_empty());
    let narration_script = if has_per_slide_narration {
        slides
            .iter()
            .map(|s| s.narration.as_str())
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" ")
    } else if parsed.narration_script.trim().is_empty() {
        format!(
            "Xin chào các bạn đến với tập {}. Hôm nay chúng ta sẽ cùng tìm hiểu về {}. {}",
            episode.index, title, episode.content_outline
        )
    } else {
        parsed.narration_script.trim().to_string()
    };

    Ok(EpisodeScript {
        title,
        description,
        tags,
        narration_script,
        slides,
    })
}

/// Builds an `EpisodeScript` directly from an episode that already has generated content
/// (`narration_script`), without making any AI API/CLI calls.
///
/// Reuses persisted `episode.slides` when present; if `episode.slides` is empty (e.g. an older
/// episode saved before slide persistence), deterministically derives clean fallback slides from
/// `episode.content_outline` or `episode.narration_script`.
pub fn build_script_from_existing_episode(episode: &Episode) -> EpisodeScript {
    let title = if episode.title.trim().is_empty() {
        format!("Tập {}", episode.index)
    } else {
        episode.title.clone()
    };

    let slides = if !episode.slides.is_empty() {
        episode.slides.clone()
    } else {
        let outline_source = if !episode.content_outline.trim().is_empty() {
            episode.content_outline.clone()
        } else {
            episode
                .narration_script
                .split(['.', '!', '?', '\n'])
                .map(str::trim)
                .filter(|s| s.chars().count() >= 10)
                .take(4)
                .map(|s| s.chars().take(80).collect::<String>())
                .collect::<Vec<_>>()
                .join("\n")
        };
        default_slides_from_episode(&title, &outline_source, &episode.description)
    };

    EpisodeScript {
        title,
        description: episode.description.clone(),
        tags: episode.tags.clone(),
        narration_script: episode.narration_script.clone(),
        slides,
    }
}

/// Generates a deterministic local sample script for Dry Run mode when no Gemini API key is set.
pub fn build_sample_episode_script(plan: &SeriesPlan, episode: &Episode) -> EpisodeScript {
    let title = if episode.title.trim().is_empty() {
        format!("Tập {}: {}", episode.index, plan.name)
    } else {
        episode.title.clone()
    };

    let outline_text = if episode.content_outline.trim().is_empty() {
        format!("Tổng quan và thực hành chi tiết cho chủ đề {}", title)
    } else {
        episode.content_outline.clone()
    };

    let mut slides = default_slides_from_episode(&title, &outline_text, &episode.description);
    let sample_narrations = [
        format!(
            "Xin chào các bạn đến với series {}. Đây là tập số {}: {}.",
            plan.name, episode.index, title
        ),
        format!(
            "Trong video hôm nay, chúng ta sẽ cùng khám phá các nội dung chính: {}. Hãy theo dõi từng bước trên màn hình và áp dụng ngay vào dự án thực tế của bạn.",
            outline_text.replace('\n', ". ")
        ),
        "Cảm ơn các bạn đã theo dõi, nhớ đăng ký kênh để đón xem tập tiếp theo nhé!".to_string(),
    ];
    for (slide, narr) in slides.iter_mut().zip(sample_narrations.into_iter()) {
        slide.tts_narration = narr.clone();
        slide.narration = narr;
    }

    let narration_script = slides
        .iter()
        .map(|s| s.narration.trim())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ");

    EpisodeScript {
        title,
        description: if episode.description.trim().is_empty() {
            format!(
                "Video tự động tạo bởi Auto YouTube Studio - Series {}",
                plan.name
            )
        } else {
            episode.description.clone()
        },
        tags: if episode.tags.is_empty() {
            vec![
                "tutorial".to_string(),
                "education".to_string(),
                "auto-youtube-studio".to_string(),
            ]
        } else {
            episode.tags.clone()
        },
        narration_script,
        slides,
    }
}

fn default_slides_from_episode(title: &str, outline: &str, description: &str) -> Vec<SlideSpec> {
    let bullets: Vec<String> = outline
        .lines()
        .map(|l| {
            l.trim()
                .trim_start_matches(['-', '*', '•'])
                .trim()
                .to_string()
        })
        .filter(|l| !l.is_empty())
        .take(4)
        .collect();

    let key_points = if bullets.is_empty() {
        vec![
            "Mục tiêu bài học và bối cảnh ứng dụng".to_string(),
            "Phân tích kiến thức trọng tâm từng bước".to_string(),
            "Thực hành ví dụ minh họa trực quan".to_string(),
        ]
    } else {
        bullets
    };

    vec![
        SlideSpec {
            heading: title.to_string(),
            bullets: vec![
                if description.trim().is_empty() {
                    "Chào mừng bạn đến với bài học hôm nay".to_string()
                } else {
                    description.chars().take(120).collect()
                },
                "Lộ trình học ngắn gọn, dễ hiểu, thực chiến".to_string(),
            ],
            code_snippet: None,
            narration: String::new(),
            tts_narration: String::new(),
        },
        SlideSpec {
            heading: "Nội dung trọng tâm".to_string(),
            bullets: key_points,
            code_snippet: None,
            narration: String::new(),
            tts_narration: String::new(),
        },
        SlideSpec {
            heading: "Tổng kết & Bước tiếp theo".to_string(),
            bullets: vec![
                "Ôn lại các điểm cốt lõi vừa học".to_string(),
                "Thực hành ngay trên máy của bạn".to_string(),
                "Đăng ký kênh để đón xem tập tiếp theo!".to_string(),
            ],
            code_snippet: None,
            narration: String::new(),
            tts_narration: String::new(),
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strip_json_fences_handles_plain_and_fenced() {
        let plain = r#"{"series_name": "Rust 101", "episodes": []}"#;
        assert_eq!(strip_json_fences(plain), plain);

        let fenced = "```json\n{\"series_name\": \"Rust 101\"}\n```";
        assert_eq!(strip_json_fences(fenced), "{\"series_name\": \"Rust 101\"}");

        let bare_fence = "```\n{\"ok\": true}\n```";
        assert_eq!(strip_json_fences(bare_fence), "{\"ok\": true}");

        let with_prose = "Here is your JSON:\n{\"ok\": 1}\nHope this helps!";
        assert_eq!(strip_json_fences(with_prose), "{\"ok\": 1}");
    }

    #[test]
    fn parse_series_plan_response_parses_and_schedules() {
        let raw = r#"```json
        {
          "series_name": "Lập trình Rust thực chiến",
          "episodes": [
            {
              "index": 1,
              "title": "Bài 1: Cài đặt Rust & Cargo",
              "description": "Hướng dẫn cài đặt môi trường Rust.",
              "tags": ["rust", "cargo", "programming"],
              "content_outline": "- Cài rustup\n- Tạo project đầu tiên",
              "target_duration_mins": 4.5
            },
            {
              "index": 2,
              "title": "Bài 2: Biến và kiểu dữ liệu",
              "description": "Tìm hiểu let, mut và scalar types.",
              "tags": ["rust", "variables"],
              "content_outline": "- Immutable mặc định\n- Kiểu số và chuỗi",
              "target_duration_mins": 9.0
            },
            {
              "index": 3,
              "title": "Bài 3: Ownership cơ bản",
              "description": "Khái niệm cốt lõi của Rust.",
              "tags": ["rust", "ownership"],
              "content_outline": "- Move semantics\n- Borrowing",
              "target_duration_mins": 1.0
            }
          ]
        }
        ```"#;

        let req = PlanRequest {
            topic: "Rust".to_string(),
            min_episodes: 3,
            min_duration_mins: 3,
            max_duration_mins: 5,
            episodes_per_day: 2,
            start_date: String::new(),
            default_publish_time: "9:5".to_string(),
            language: "Vietnamese".to_string(),
            extra_instructions: String::new(),
        };

        let plan = parse_series_plan_response(raw, &req).expect("plan should parse");
        assert_eq!(plan.name, "Lập trình Rust thực chiến");
        assert_eq!(plan.episodes.len(), 3);
        assert_eq!(plan.request.default_publish_time, "09:05");
        assert!(plan.episodes.iter().all(|e| e.scheduled_time == "09:05"));
        assert_eq!(plan.episodes[0].target_duration_mins, 4.5);
        // Clamped to max 5.0 and min 3.0
        assert_eq!(plan.episodes[1].target_duration_mins, 5.0);
        assert_eq!(plan.episodes[2].target_duration_mins, 3.0);
        // With 2 episodes/day, ep 1 & 2 share day 0, ep 3 is day 1
        assert_eq!(
            plan.episodes[0].scheduled_date,
            plan.episodes[1].scheduled_date
        );
        assert_ne!(
            plan.episodes[1].scheduled_date,
            plan.episodes[2].scheduled_date
        );
    }

    #[test]
    fn parse_episode_script_response_handles_slides_and_code() {
        let ep = Episode {
            index: 1,
            title: "Bài 1: Hello Rust".to_string(),
            ..Episode::default()
        };
        let raw = r#"```json
        {
          "title": "Bài 1: Hello Rust trong 4 phút",
          "description": "Mô tả SEO",
          "tags": ["rust", "hello"],
          "narration_script": "Xin chào các bạn đến với bài học Rust đầu tiên.",
          "slides": [
            {
              "heading": "Hello World",
              "bullets": ["Hàm main là điểm bắt đầu", "Dùng macro println!"],
              "code_snippet": "fn main() {\n    println!(\"Hello, Rust!\");\n}"
            }
          ]
        }
        ```"#;

        let script = parse_episode_script_response(raw, &ep).expect("script should parse");
        assert_eq!(script.title, "Bài 1: Hello Rust trong 4 phút");
        assert_eq!(script.slides.len(), 1);
        assert!(script.slides[0].code_snippet.is_some());
        assert_eq!(script.slides[0].narration, "");
        assert_eq!(
            script.narration_script,
            "Xin chào các bạn đến với bài học Rust đầu tiên."
        );
        assert_eq!(script.tags, vec!["rust", "hello"]);
    }

    #[test]
    fn parse_episode_script_response_parses_per_slide_narration_and_reconstructs_script() {
        let ep = Episode {
            index: 2,
            title: "Bài 2: Ownership".to_string(),
            ..Episode::default()
        };
        let raw = r#"```json
        {
          "title": "Bài 2: Ownership trong Rust",
          "description": "Giải thích Ownership",
          "tags": ["rust", "ownership"],
          "narration_script": "Top-level text that should be replaced by slide narrations.",
          "slides": [
            {
              "heading": "Vấn đề bộ nhớ",
              "bullets": ["Không cần GC", "An toàn lúc biên dịch"],
              "code_snippet": null,
              "narration": "  Xin chào các bạn, hôm nay ta tìm hiểu Ownership.  "
            },
            {
              "heading": "Move Semantics",
              "bullets": ["Một chủ sở hữu", "Tự động drop"],
              "code_snippet": "let s2 = s1;",
              "narration": "Khi gán s1 cho s2, quyền sở hữu được chuyển giao hoàn toàn."
            },
            {
              "heading": "Tổng kết",
              "bullets": ["Zero-cost safety"],
              "code_snippet": null,
              "narration": "Nhờ đó Rust vừa nhanh vừa không rò rỉ bộ nhớ."
            }
          ]
        }
        ```"#;

        let script = parse_episode_script_response(raw, &ep).expect("script should parse");
        assert_eq!(script.slides.len(), 3);
        assert_eq!(
            script.slides[0].narration,
            "Xin chào các bạn, hôm nay ta tìm hiểu Ownership."
        );
        assert_eq!(
            script.slides[1].narration,
            "Khi gán s1 cho s2, quyền sở hữu được chuyển giao hoàn toàn."
        );
        assert_eq!(
            script.slides[2].narration,
            "Nhờ đó Rust vừa nhanh vừa không rò rỉ bộ nhớ."
        );
        assert_eq!(
            script.narration_script,
            "Xin chào các bạn, hôm nay ta tìm hiểu Ownership. Khi gán s1 cho s2, quyền sở hữu được chuyển giao hoàn toàn. Nhờ đó Rust vừa nhanh vừa không rò rỉ bộ nhớ."
        );
    }

    #[test]
    fn parse_episode_script_response_preserves_legacy_json_without_slide_narration() {
        let ep = Episode {
            index: 5,
            title: "Legacy Episode".to_string(),
            ..Episode::default()
        };
        let raw = r#"{
          "title": "Legacy Episode",
          "description": "Mô tả cũ",
          "tags": ["legacy"],
          "narration_script": "Đây là lời thoại tổng của tập cũ không có narration theo từng slide.",
          "slides": [
            {
              "heading": "Slide 1",
              "bullets": ["Ý chính 1"]
            },
            {
              "heading": "Slide 2",
              "bullets": ["Ý chính 2"],
              "code_snippet": null
            }
          ]
        }"#;

        let script = parse_episode_script_response(raw, &ep).expect("legacy script should parse");
        assert_eq!(script.slides.len(), 2);
        assert!(script.slides.iter().all(|s| s.narration.is_empty()));
        assert_eq!(
            script.narration_script,
            "Đây là lời thoại tổng của tập cũ không có narration theo từng slide."
        );
    }

    #[test]
    fn build_sample_episode_script_populates_per_slide_narration() {
        let plan = SeriesPlan {
            name: "Rust Systems".to_string(),
            ..SeriesPlan::default()
        };
        let ep = Episode {
            index: 1,
            title: "Giới thiệu Rust".to_string(),
            content_outline: "- Ownership\n- Borrowing".to_string(),
            ..Episode::default()
        };

        let sample = build_sample_episode_script(&plan, &ep);
        assert!(!sample.slides.is_empty());
        assert!(sample.slides.iter().all(|s| !s.narration.trim().is_empty()));
        assert!(sample
            .slides
            .iter()
            .all(|s| !s.tts_narration.trim().is_empty()));
        let joined = sample
            .slides
            .iter()
            .map(|s| s.narration.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        assert_eq!(sample.narration_script, joined);
    }

    #[test]
    fn parse_episode_script_response_supports_dual_narration_and_tts_fallback() {
        let ep = Episode {
            index: 6,
            title: "C++ vs Rust Cache".to_string(),
            ..Episode::default()
        };
        let raw = r#"```json
        {
          "title": "C++ vs Rust: Vì sao Cache quyết định hiệu năng?",
          "description": "So sánh C++ và Rust",
          "tags": ["cpp", "rust", "cache"],
          "narration_script": "Ignored legacy text when slides carry narration.",
          "slides": [
            {
              "heading": "C++ vs Rust",
              "bullets": ["CPU Cache", "Zero-Cost"],
              "code_snippet": null,
              "narration": "  Hôm nay ta so sánh C++ và Rust khi tối ưu Cache.  ",
              "tts_narration": "  Hôm nay, ta so sánh Xi cộng cộng và Rớt khi tối ưu Két.  "
            },
            {
              "heading": "SQL Queue",
              "bullets": ["Mutex", "Thread"],
              "code_snippet": "let q = Mutex::new(vec![]);",
              "narration": "   ",
              "tts_narration": "  Khi hàng đợi Ét qui eo bị nghẽn, Miu tếch sẽ khóa luồng.  "
            },
            {
              "heading": "Legacy Slide",
              "bullets": ["Backwards compatible"],
              "code_snippet": null,
              "narration": "Tối ưu dữ liệu trong RAM giúp giảm độ trễ rõ rệt."
            }
          ]
        }
        ```"#;

        let script = parse_episode_script_response(raw, &ep).expect("dual narration should parse");
        assert_eq!(script.slides.len(), 3);

        // Slide 0: both display narration and phonetic tts_narration are trimmed and kept distinct
        assert_eq!(
            script.slides[0].narration,
            "Hôm nay ta so sánh C++ và Rust khi tối ưu Cache."
        );
        assert_eq!(
            script.slides[0].tts_narration,
            "Hôm nay, ta so sánh Xi cộng cộng và Rớt khi tối ưu Két."
        );

        // Slide 1: empty display narration falls back to trimmed tts_narration
        assert_eq!(
            script.slides[1].narration,
            "Khi hàng đợi Ét qui eo bị nghẽn, Miu tếch sẽ khóa luồng."
        );
        assert_eq!(
            script.slides[1].tts_narration,
            "Khi hàng đợi Ét qui eo bị nghẽn, Miu tếch sẽ khóa luồng."
        );

        // Slide 2: omitted tts_narration deserializes as empty string (backwards compatible)
        assert_eq!(
            script.slides[2].narration,
            "Tối ưu dữ liệu trong RAM giúp giảm độ trễ rõ rệt."
        );
        assert!(script.slides[2].tts_narration.is_empty());

        // Top-level narration_script uses clean display narration (preserving C++, Rust, Cache)
        assert_eq!(
            script.narration_script,
            "Hôm nay ta so sánh C++ và Rust khi tối ưu Cache. Khi hàng đợi Ét qui eo bị nghẽn, Miu tếch sẽ khóa luồng. Tối ưu dữ liệu trong RAM giúp giảm độ trễ rõ rệt."
        );
    }

    #[test]
    fn parse_episode_outline_response_handles_fenced_json_and_fallbacks() {
        let ep = Episode {
            index: 2,
            title: "Tập 2: Ownership cũ".to_string(),
            description: "Mô tả cũ".to_string(),
            tags: vec!["rust".to_string()],
            content_outline: "- Outline cũ".to_string(),
            ..Episode::default()
        };

        let raw = r#"```json
        {
          "title": "Tập 2: Hiểu sâu Ownership trong Rust",
          "description": "Giải thích trực quan cơ chế quản lý bộ nhớ không cần GC.",
          "tags": ["rust", "ownership", "memory"],
          "content_outline": "- Hook: Vì sao Rust không cần GC?\n- Phần 1: 3 quy tắc Ownership\n- Phần 2: Move vs Clone\n- Tổng kết: Lỗi thường gặp"
        }
        ```"#;

        let parsed = parse_episode_outline_response(raw, &ep).expect("outline should parse");
        assert_eq!(parsed.title, "Tập 2: Hiểu sâu Ownership trong Rust");
        assert_eq!(
            parsed.description,
            "Giải thích trực quan cơ chế quản lý bộ nhớ không cần GC."
        );
        assert_eq!(parsed.tags, vec!["rust", "ownership", "memory"]);
        assert!(parsed.content_outline.contains("3 quy tắc Ownership"));

        // Empty fields fall back cleanly to existing episode values
        let raw_partial =
            r#"{"title": "  ", "description": "", "tags": [], "content_outline": "- Outline mới"}"#;
        let fallback = parse_episode_outline_response(raw_partial, &ep)
            .expect("partial outline should fall back cleanly");
        assert_eq!(fallback.title, "Tập 2: Ownership cũ");
        assert_eq!(fallback.description, "Mô tả cũ");
        assert_eq!(fallback.tags, vec!["rust"]);
        assert_eq!(fallback.content_outline, "- Outline mới");
    }

    #[test]
    fn parse_available_models_filters_generate_content_and_strips_prefix() {
        let payload = json!({
            "models": [
                {
                    "name": "models/text-embedding-004",
                    "displayName": "Text Embedding 004",
                    "description": "Embedding only",
                    "supportedGenerationMethods": ["embedContent"]
                },
                {
                    "name": "models/gemini-2.0-flash",
                    "displayName": "Gemini 2.0 Flash",
                    "description": "Fast model",
                    "supportedGenerationMethods": ["generateContent", "countTokens"]
                },
                {
                    "name": "models/gemini-2.5-pro",
                    "displayName": "Gemini 2.5 Pro",
                    "description": "Pro model",
                    "supportedGenerationMethods": ["generateContent"]
                },
                {
                    "name": "models/gemini-2.5-flash",
                    "displayName": "Gemini 2.5 Flash",
                    "description": "Newest flash model",
                    "supportedGenerationMethods": ["generateContent"]
                },
                {
                    "name": "models/gemma-3-27b-it",
                    "displayName": "Gemma 3",
                    "description": "Open model",
                    "supportedGenerationMethods": ["generateContent"]
                }
            ],
            "nextPageToken": "page-2-token"
        });

        let (parsed, next_token) =
            parse_available_models_page(&payload).expect("models page should parse");
        assert_eq!(next_token.as_deref(), Some("page-2-token"));
        // text-embedding-004 is filtered out
        assert_eq!(parsed.len(), 4);
        assert!(parsed.iter().all(|m| !m.id.starts_with("models/")));

        let sorted = sort_and_dedup_models(parsed);
        // Only gemini-* kept when gemini-* models are present, sorted newest flash -> pro -> older
        let ids: Vec<&str> = sorted.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(
            ids,
            vec!["gemini-2.5-flash", "gemini-2.5-pro", "gemini-2.0-flash"]
        );
    }

    #[test]
    fn format_active_skills_prompt_respects_enabled_and_scope() {
        use crate::models::SkillScope;

        let skills = vec![
            AiSkill {
                id: "1".to_string(),
                name: "Both Skill".to_string(),
                description: "Applies everywhere".to_string(),
                content: "Rule for both".to_string(),
                source_url: None,
                scope: SkillScope::Both,
                enabled: true,
                updated_at: String::new(),
                ..AiSkill::default()
            },
            AiSkill {
                id: "2".to_string(),
                name: "Planning Only".to_string(),
                description: "Series structure".to_string(),
                content: "Rule for planning".to_string(),
                source_url: None,
                scope: SkillScope::Planning,
                enabled: true,
                updated_at: String::new(),
                ..AiSkill::default()
            },
            AiSkill {
                id: "3".to_string(),
                name: "Scripting Only".to_string(),
                description: "Narration tone".to_string(),
                content: "Rule for scripting".to_string(),
                source_url: None,
                scope: SkillScope::Scripting,
                enabled: true,
                updated_at: String::new(),
                ..AiSkill::default()
            },
            AiSkill {
                id: "4".to_string(),
                name: "Disabled Skill".to_string(),
                description: "Should never appear".to_string(),
                content: "Disabled rule".to_string(),
                source_url: None,
                scope: SkillScope::Both,
                enabled: false,
                updated_at: String::new(),
                ..AiSkill::default()
            },
        ];

        let plan_prompt = format_active_skills_prompt(&skills, true);
        assert!(plan_prompt.contains("=== ACTIVE AI SKILLS (FOLLOW STRICTLY) ==="));
        assert!(plan_prompt.contains("Both Skill"));
        assert!(plan_prompt.contains("Rule for both"));
        assert!(plan_prompt.contains("Planning Only"));
        assert!(plan_prompt.contains("Rule for planning"));
        assert!(!plan_prompt.contains("Scripting Only"));
        assert!(!plan_prompt.contains("Disabled Skill"));

        let script_prompt = format_active_skills_prompt(&skills, false);
        assert!(script_prompt.contains("=== ACTIVE AI SKILLS (FOLLOW STRICTLY) ==="));
        assert!(script_prompt.contains("Both Skill"));
        assert!(script_prompt.contains("Scripting Only"));
        assert!(script_prompt.contains("Rule for scripting"));
        assert!(!script_prompt.contains("Planning Only"));
        assert!(!script_prompt.contains("Disabled Skill"));

        let empty_prompt = format_active_skills_prompt(&skills[3..], true);
        assert!(empty_prompt.is_empty());
    }

    #[test]
    fn is_retryable_status_classifies_transient_vs_client_errors() {
        use reqwest::StatusCode;

        assert!(is_retryable_status(StatusCode::TOO_MANY_REQUESTS));
        assert!(is_retryable_status(StatusCode::INTERNAL_SERVER_ERROR));
        assert!(is_retryable_status(StatusCode::BAD_GATEWAY));
        assert!(is_retryable_status(StatusCode::SERVICE_UNAVAILABLE));
        assert!(is_retryable_status(StatusCode::GATEWAY_TIMEOUT));

        assert!(!is_retryable_status(StatusCode::OK));
        assert!(!is_retryable_status(StatusCode::BAD_REQUEST));
        assert!(!is_retryable_status(StatusCode::UNAUTHORIZED));
        assert!(!is_retryable_status(StatusCode::FORBIDDEN));
        assert!(!is_retryable_status(StatusCode::NOT_FOUND));
    }

    #[test]
    fn compute_retry_delay_secs_follows_backoff_and_retry_after_clamping() {
        // Default backoff progression: [3, 6, 12, 20]
        assert_eq!(compute_retry_delay_secs(0, None), 3);
        assert_eq!(compute_retry_delay_secs(1, None), 6);
        assert_eq!(compute_retry_delay_secs(2, None), 12);
        assert_eq!(compute_retry_delay_secs(3, None), 20);
        // Out-of-bounds attempt index clamps to the last backoff entry
        assert_eq!(compute_retry_delay_secs(8, None), 20);

        // Retry-After header overrides default when larger, clamped to 1..=60
        assert_eq!(compute_retry_delay_secs(0, Some("15")), 15);
        assert_eq!(compute_retry_delay_secs(0, Some(" 25 ")), 25);
        assert_eq!(compute_retry_delay_secs(0, Some("120")), 60);
        assert_eq!(compute_retry_delay_secs(1, Some("999")), 60);

        // Smaller or zero Retry-After still respects default backoff minimum
        assert_eq!(compute_retry_delay_secs(0, Some("0")), 3);
        assert_eq!(compute_retry_delay_secs(2, Some("5")), 12);

        // Non-numeric Retry-After (e.g. HTTP-date or invalid string) falls back to default
        assert_eq!(
            compute_retry_delay_secs(1, Some("Wed, 21 Oct 2026 07:28:00 GMT")),
            6
        );
        assert_eq!(compute_retry_delay_secs(0, Some("invalid")), 3);
    }

    #[test]
    fn extract_gemini_cli_response_text_handles_envelopes_notices_fences_and_plain_json() {
        // 1. Standard CLI JSON envelope with "response"
        let env_resp = r#"{"response": "{\"ok\": true}", "stats": {"totalTokens": 42}}"#;
        let out1 = extract_gemini_cli_response_text(env_resp).expect("envelope should parse");
        assert_eq!(out1, r#"{"ok": true}"#);

        // 2. Leading startup notice lines before JSON envelope
        let with_notices = "Loaded cached credentials.\nUsing Gemini Pro session...\n{\n  \"response\": \"```json\\n{\\\"series_name\\\": \\\"Rust Pro\\\"}\\n```\",\n  \"stats\": {}\n}\n";
        let out2 =
            extract_gemini_cli_response_text(with_notices).expect("notice + envelope should parse");
        assert_eq!(strip_json_fences(&out2), r#"{"series_name": "Rust Pro"}"#);

        // 3. Alternative "text" envelope field
        let text_env = r#"{"text": "{\"hello\": \"world\"}"}"#;
        let out3 = extract_gemini_cli_response_text(text_env).expect("text envelope should parse");
        assert_eq!(out3, r#"{"hello": "world"}"#);

        // 4. Direct plain JSON without outer CLI envelope
        let plain_json = r#"{"series_name": "Rust 101", "episodes": []}"#;
        let out4 = extract_gemini_cli_response_text(plain_json).expect("plain JSON should pass");
        assert_eq!(out4, plain_json);

        // 5. CLI error envelope returns Err
        let err_env = r#"{"error": {"message": "Quota exceeded"}}"#;
        let err = extract_gemini_cli_response_text(err_env).unwrap_err();
        assert!(err.to_string().contains("Quota exceeded"));

        // 6. Empty stdout returns Err
        assert!(extract_gemini_cli_response_text("   \n  ").is_err());
    }

    #[test]
    fn resolve_cli_model_arg_treats_blank_and_auto_as_default() {
        let mut settings = AppSettings::default();
        settings.gemini_model = String::new();
        assert_eq!(resolve_cli_model_arg(&settings), None);

        settings.gemini_model = "  AUTO  ".to_string();
        assert_eq!(resolve_cli_model_arg(&settings), None);

        settings.gemini_model = "models/gemini-2.5-pro".to_string();
        assert_eq!(
            resolve_cli_model_arg(&settings).as_deref(),
            Some("gemini-2.5-pro")
        );
    }

    #[test]
    fn agy_stream_json_args_input_and_response_parsing() {
        let mut settings = AppSettings::default();
        settings.gemini_backend = GeminiBackend::Cli;
        settings.gemini_model = "gemini-3.6-flash-high".to_string();

        let pass1 = build_agy_pass1_args(&settings);
        assert!(pass1
            .windows(2)
            .any(|w| w == ["--input-format", "stream-json"]));
        assert!(pass1
            .windows(2)
            .any(|w| w == ["--output-format", "stream-json"]));
        assert!(pass1.contains(&"--disable-slash-commands".to_string()));
        assert!(pass1
            .windows(2)
            .any(|w| w == ["--model", "gemini-3.6-flash-high"]));

        let extra_dir = Path::new("output/plan_1");
        let pass2 = build_agy_pass2_args(&settings, &[extra_dir]);
        assert!(pass2.windows(2).any(|w| w == ["--mode", "accept-edits"]));
        assert!(pass2.contains(&"--dangerously-skip-permissions".to_string()));
        assert!(pass2
            .windows(2)
            .any(|w| w == ["--add-dir", "output/plan_1"]));

        let input_line = build_agy_stream_input_line("Xin chào \"Tiếng Việt\"\nDòng 2")
            .expect("NDJSON input line should serialize");
        assert!(input_line.ends_with('\n'));
        let parsed_in: Value = serde_json::from_str(input_line.trim()).expect("valid JSON");
        assert_eq!(parsed_in["event"], "user");
        assert_eq!(
            parsed_in["message"]["content"],
            "Xin chào \"Tiếng Việt\"\nDòng 2"
        );

        let combined = prepend_cli_system_prompt("System prompt", "User prompt");
        assert_eq!(combined, "System prompt\n\n---\n\nUser prompt");
        assert_eq!(
            prepend_cli_system_prompt("   ", "User prompt"),
            "User prompt"
        );

        // Parse real `agy --output-format stream-json` NDJSON transcript
        let ndjson_ok = concat!(
            r#"{"event":"init","conversation_id":"c1","init":{"cwd":"/proj","tools":[],"permission_mode":"request-review"}}"#,
            "\n",
            r#"{"event":"step_update","step_update":{"step_index":1,"state":"DONE","step_type":"agent_response","text_delta":"{\"ok\": true}\n"}}"#,
            "\n",
            r#"{"event":"result","result":{"conversation_id":"c1","status":"SUCCESS","response":"{\"ok\": true}\n","num_turns":1}}"#,
            "\n",
        );
        let extracted = extract_gemini_cli_response_text(ndjson_ok)
            .expect("stream-json result event should parse");
        assert_eq!(strip_json_fences(&extracted), r#"{"ok": true}"#);

        // Parse `agy` ERROR status event
        let ndjson_err = r#"{"event":"result","result":{"conversation_id":"","status":"ERROR","response":"","error":"invalid model selection"}}"#;
        let err = extract_gemini_cli_response_text(ndjson_err).unwrap_err();
        assert!(err.to_string().contains("invalid model selection"));
    }

    #[test]
    fn extract_cli_failure_detail_preserves_stderr_and_detects_invalid_model() {
        // When stdout is empty and stderr has the real error (e.g. command not found),
        // stderr MUST be reported instead of "trả về kết quả rỗng".
        let detail = extract_cli_failure_detail(
            "",
            "'agy' is not recognized as an internal or external command,\r\noperable program or batch file.\r\n",
        );
        assert!(detail.contains("not recognized"));
        assert!(!detail.contains("kết quả rỗng"));

        // When stdout contains a structured agy ERROR result envelope, extract that error message
        let model_err_stdout = r#"{"event":"result","result":{"conversation_id":"","status":"ERROR","response":"","error":"invalid model selection (--model \"gemini-2.5-flash\")"}}"#;
        let model_detail =
            extract_cli_failure_detail(model_err_stdout, "error: invalid model selection");
        assert!(model_detail.contains("invalid model selection"));
        assert!(is_invalid_model_cli_error(&model_detail));
        assert!(!is_invalid_model_cli_error("network timeout"));

        // Passing None model omits --model flag so agy uses its default model
        let no_model_args = build_agy_pass1_args_with_model(None);
        assert!(!no_model_args.contains(&"--model".to_string()));
        let no_model_pass2 = build_agy_pass2_args_with_model(None, &[]);
        assert!(!no_model_pass2.contains(&"--model".to_string()));

        // Explicit path with directory separator is preserved verbatim
        let explicit = resolve_agy_cli_path(r"C:\custom\bin\agy.exe");
        assert_eq!(explicit, r"C:\custom\bin\agy.exe");
    }

    #[test]
    fn build_script_from_existing_episode_reuses_slides_and_derives_fallback_locally() {
        let stored_slides = vec![
            SlideSpec {
                heading: "Mở đầu".to_string(),
                bullets: vec!["Điểm A".to_string(), "Điểm B".to_string()],
                code_snippet: None,
                narration: "Xin chào các bạn đến với phần mở đầu.".to_string(),
                tts_narration: "Xin chào các bạn, đến với phần mở đầu.".to_string(),
            },
            SlideSpec {
                heading: "Ví dụ Rust".to_string(),
                bullets: vec!["Ownership".to_string()],
                code_snippet: Some("let x = String::from(\"hi\");".to_string()),
                narration: "Hãy xem ví dụ Ownership trong Rust.".to_string(),
                tts_narration: "Hãy xem ví dụ Ô nơ síp trong Rớt.".to_string(),
            },
        ];

        let ep_with_slides = Episode {
            index: 3,
            title: "Rust Ownership".to_string(),
            description: "Giải thích ownership dễ hiểu".to_string(),
            tags: vec!["rust".to_string(), "ownership".to_string()],
            content_outline: "- Hook\n- Core".to_string(),
            narration_script: "Xin chào các bạn đến với bài Rust Ownership.".to_string(),
            slides: stored_slides.clone(),
            ..Episode::default()
        };

        let reused = build_script_from_existing_episode(&ep_with_slides);
        assert_eq!(reused.title, "Rust Ownership");
        assert_eq!(reused.description, "Giải thích ownership dễ hiểu");
        assert_eq!(
            reused.tags,
            vec!["rust".to_string(), "ownership".to_string()]
        );
        assert_eq!(
            reused.narration_script,
            "Xin chào các bạn đến với bài Rust Ownership."
        );
        assert_eq!(reused.slides, stored_slides);

        // Older episode with narration_script but empty slides derives non-empty slides locally
        let ep_without_slides = Episode {
            index: 4,
            title: "Borrow Checker".to_string(),
            description: "Hiểu rõ borrow checker".to_string(),
            tags: vec!["rust".to_string()],
            content_outline: String::new(),
            narration_script: "Borrow checker giúp ngăn lỗi bộ nhớ ngay lúc biên dịch. Bạn không cần garbage collector. Mỗi giá trị chỉ có một chủ sở hữu duy nhất.".to_string(),
            slides: Vec::new(),
            ..Episode::default()
        };

        let derived = build_script_from_existing_episode(&ep_without_slides);
        assert_eq!(derived.title, "Borrow Checker");
        assert_eq!(derived.narration_script, ep_without_slides.narration_script);
        assert!(!derived.slides.is_empty());
        assert!(derived.slides.iter().all(|s| !s.heading.trim().is_empty()));
    }

    #[test]
    fn recommended_slide_count_range_targets_fast_micro_scenes_and_clamps() {
        // 3–5 min videos target ~9–12 fast kinetic micro-scenes/min (~30–55 scenes)
        assert_eq!(recommended_slide_count_range(3.0), (27, 36));
        assert_eq!(recommended_slide_count_range(4.0), (36, 48));
        assert_eq!(recommended_slide_count_range(5.0), (45, 60));

        // Shorter videos clamp to >= 8 micro-scenes
        let (min_short, max_short) = recommended_slide_count_range(0.5);
        assert!(min_short >= 8);
        assert!(max_short > min_short);

        // Longer videos scale up and clamp to <= 96 so JSON stays well-structured
        let (min_long, max_long) = recommended_slide_count_range(12.0);
        assert_eq!(min_long, 80);
        assert_eq!(max_long, 96);
    }

    #[test]
    fn parse_series_plan_response_uses_start_date_and_falls_back_to_today() {
        let raw = r#"{
            "series_name": "Rust Systems",
            "episodes": [
                {"index": 1, "title": "Ep 1", "description": "D1", "tags": ["rust"], "content_outline": "O1", "target_duration_mins": 4.0},
                {"index": 2, "title": "Ep 2", "description": "D2", "tags": ["rust"], "content_outline": "O2", "target_duration_mins": 4.0},
                {"index": 3, "title": "Ep 3", "description": "D3", "tags": ["rust"], "content_outline": "O3", "target_duration_mins": 4.0}
            ]
        }"#;

        let req_explicit = PlanRequest {
            topic: "Rust".to_string(),
            episodes_per_day: 1,
            start_date: "2026-12-30".to_string(),
            default_publish_time: "20:15".to_string(),
            ..PlanRequest::default()
        };
        let plan = parse_series_plan_response(raw, &req_explicit).unwrap();
        assert_eq!(plan.request.start_date, "2026-12-30");
        assert_eq!(plan.episodes[0].scheduled_date, "2026-12-30");
        assert_eq!(plan.episodes[1].scheduled_date, "2026-12-31");
        assert_eq!(plan.episodes[2].scheduled_date, "2027-01-01");
        assert_eq!(plan.episodes[0].scheduled_time, "20:15");

        let today = Local::now().date_naive();
        let req_invalid = PlanRequest {
            topic: "Rust".to_string(),
            episodes_per_day: 1,
            start_date: "invalid-date".to_string(),
            ..PlanRequest::default()
        };
        let fallback_plan = parse_series_plan_response(raw, &req_invalid).unwrap();
        assert_eq!(
            fallback_plan.episodes[0].scheduled_date,
            today.format("%Y-%m-%d").to_string()
        );
        assert_eq!(
            fallback_plan.episodes[1].scheduled_date,
            (today + Duration::days(1)).format("%Y-%m-%d").to_string()
        );
    }

    #[test]
    fn summarize_agy_stream_event_handles_tool_calls_results_thinking_init_and_errors() {
        // 1. Init event
        let init_line = r#"{"event":"init","conversation_id":"c1","init":{"model":"gemini-2.5-pro","permission_mode":"accept-edits","tools":["read_file","edit_file"]}}"#;
        let init_items = summarize_agy_stream_event(init_line);
        assert_eq!(init_items.len(), 1);
        match &init_items[0] {
            AgyStreamLogItem::Log { level, message } => {
                assert_eq!(*level, LogLevel::Info);
                assert!(message.contains("gemini-2.5-pro"));
                assert!(message.contains("accept-edits"));
                assert!(message.contains("2 tools"));
            }
            other => panic!("expected Log, got {other:?}"),
        }

        // 2. Top-level tool_call with path (and ignores huge file content)
        let tc_line = r#"{"event":"tool_call","name":"write_file","input":{"Path":"src/GeneratedEpisode.tsx","Content":"HUGE_SECRET_FILE_BODY_DO_NOT_DUMP"}}"#;
        let tc_items = summarize_agy_stream_event(tc_line);
        assert_eq!(tc_items.len(), 1);
        match &tc_items[0] {
            AgyStreamLogItem::Log { level, message } => {
                assert_eq!(*level, LogLevel::Step);
                assert!(message.contains("write_file"));
                assert!(message.contains("src/GeneratedEpisode.tsx"));
                assert!(!message.contains("HUGE_SECRET_FILE_BODY"));
            }
            other => panic!("expected Step Log, got {other:?}"),
        }

        // 3. Nested message.content[] with thinking + tool_use + text
        let nested_line = r#"{"type":"assistant","message":{"content":[{"type":"thinking","thinking":"Kiểm tra file cấu hình"},{"type":"tool_use","name":"run_command","input":{"CommandLine":"npx tsc --noEmit"}},{"type":"text","text":"Đang biên dịch..."}]}}"#;
        let nested_items = summarize_agy_stream_event(nested_line);
        assert_eq!(nested_items.len(), 3);
        assert_eq!(
            nested_items[0],
            AgyStreamLogItem::ThinkingDelta("Kiểm tra file cấu hình".to_string())
        );
        match &nested_items[1] {
            AgyStreamLogItem::Log { level, message } => {
                assert_eq!(*level, LogLevel::Step);
                assert!(message.contains("run_command"));
                assert!(message.contains("npx tsc --noEmit"));
            }
            other => panic!("expected Step Log, got {other:?}"),
        }
        assert_eq!(
            nested_items[2],
            AgyStreamLogItem::TextDelta("Đang biên dịch...".to_string())
        );

        // 4. Tool results: ok with summary -> Info; ok empty -> skipped; error -> Warning
        let tr_ok = r#"{"event":"tool_result","name":"read_file","is_error":false,"content":"Read 120 lines successfully"}"#;
        let tr_ok_items = summarize_agy_stream_event(tr_ok);
        assert_eq!(tr_ok_items.len(), 1);
        match &tr_ok_items[0] {
            AgyStreamLogItem::Log { level, message } => {
                assert_eq!(*level, LogLevel::Info);
                assert!(message.contains("read_file"));
                assert!(message.contains("Read 120 lines"));
            }
            other => panic!("expected Info Log, got {other:?}"),
        }

        let tr_empty = r#"{"event":"tool_result","name":"noop","is_error":false,"content":"   "}"#;
        assert!(summarize_agy_stream_event(tr_empty).is_empty());

        let tr_err = r#"{"type":"tool_result","tool_name":"edit_file","is_error":true,"content":"Target not found"}"#;
        let tr_err_items = summarize_agy_stream_event(tr_err);
        assert_eq!(tr_err_items.len(), 1);
        match &tr_err_items[0] {
            AgyStreamLogItem::Log { level, message } => {
                assert_eq!(*level, LogLevel::Warning);
                assert!(message.contains("edit_file"));
                assert!(message.contains("Target not found"));
            }
            other => panic!("expected Warning Log, got {other:?}"),
        }

        // 5. Thinking events (top-level + step_update)
        let thought_line = r#"{"event":"thought","thought":"Phân tích cấu trúc slide"}"#;
        assert_eq!(
            summarize_agy_stream_event(thought_line),
            vec![AgyStreamLogItem::ThinkingDelta(
                "Phân tích cấu trúc slide".to_string()
            )]
        );
        let step_thought = r#"{"event":"step_update","step_update":{"step_type":"thinking","text_delta":"Bước 1..."}}"#;
        assert_eq!(
            summarize_agy_stream_event(step_thought),
            vec![AgyStreamLogItem::ThinkingDelta("Bước 1...".to_string())]
        );

        // 6. Result success with metrics and Result error + top-level error
        let res_ok = r#"{"event":"result","result":{"status":"SUCCESS","num_turns":3,"duration_ms":4250,"usage":{"input_tokens":800,"output_tokens":450}}}"#;
        let res_ok_items = summarize_agy_stream_event(res_ok);
        assert_eq!(res_ok_items.len(), 1);
        match &res_ok_items[0] {
            AgyStreamLogItem::Log { level, message } => {
                assert_eq!(*level, LogLevel::Success);
                assert!(message.contains("3 lượt"));
                assert!(message.contains("4.2s") || message.contains("4.3s"));
                assert!(message.contains("1250 tokens"));
            }
            other => panic!("expected Success Log, got {other:?}"),
        }

        let res_err = r#"{"event":"result","result":{"status":"ERROR","error":"quota exceeded"}}"#;
        let res_err_items = summarize_agy_stream_event(res_err);
        assert_eq!(res_err_items.len(), 1);
        match &res_err_items[0] {
            AgyStreamLogItem::Log { level, message } => {
                assert_eq!(*level, LogLevel::Error);
                assert!(message.contains("quota exceeded"));
            }
            other => panic!("expected Error Log, got {other:?}"),
        }

        let err_event = r#"{"type":"error","error":{"message":"Authentication failed"}}"#;
        let err_items = summarize_agy_stream_event(err_event);
        assert_eq!(err_items.len(), 1);
        match &err_items[0] {
            AgyStreamLogItem::Log { level, message } => {
                assert_eq!(*level, LogLevel::Error);
                assert!(message.contains("Authentication failed"));
            }
            other => panic!("expected Error Log, got {other:?}"),
        }

        // 7. Long Vietnamese payload truncation & secret redaction
        let long_query = "Tìm kiếm kiến trúc bộ nhớ Rust ".repeat(12);
        let long_tc = json!({
            "event": "tool_call",
            "name": "search_web",
            "input": { "query": long_query }
        })
        .to_string();
        let long_items = summarize_agy_stream_event(&long_tc);
        assert_eq!(long_items.len(), 1);
        match &long_items[0] {
            AgyStreamLogItem::Log { level, message } => {
                assert_eq!(*level, LogLevel::Step);
                assert!(message.ends_with("..."));
                assert!(message.chars().count() <= 145);
            }
            other => panic!("expected truncated Step Log, got {other:?}"),
        }

        let secret_tc = r#"{"event":"tool_call","name":"run_command","input":{"command":"curl -H 'Authorization: Bearer super_secret_tok' https://api.test?api_key=abc123"}}"#;
        let secret_items = summarize_agy_stream_event(secret_tc);
        match &secret_items[0] {
            AgyStreamLogItem::Log { message, .. } => {
                assert!(!message.contains("super_secret_tok"));
                assert!(!message.contains("abc123"));
                assert!(message.contains("[REDACTED]"));
            }
            other => panic!("expected redacted Log, got {other:?}"),
        }

        // 8. Invalid JSON, blank lines, plain notices -> empty
        assert!(summarize_agy_stream_event("").is_empty());
        assert!(summarize_agy_stream_event("   \n").is_empty());
        assert!(summarize_agy_stream_event("Loading session...").is_empty());
        assert!(summarize_agy_stream_event("{not valid json}").is_empty());
    }

    #[test]
    fn agy_stream_log_coalescer_batches_thinking_and_throttles_text_deltas() {
        let logger = AppLogger::default();
        let mut coalescer = AgyStreamLogCoalescer::default();

        // Feed many tiny thinking deltas (should NOT emit 1 log per token)
        for _ in 0..10 {
            coalescer.push_line(
                r#"{"event":"thought","thought":"đang phân tích "}"#,
                "Agy/Pass2",
                &logger,
            );
        }
        // 10 * 15 = 150 chars -> should have flushed 1 chunk (>= 120 chars), leaving remainder buffered
        let entries_mid = logger.buffer().entries();
        assert_eq!(entries_mid.len(), 1);
        assert_eq!(entries_mid[0].level, LogLevel::Info);
        assert!(entries_mid[0].message.starts_with("[Suy nghĩ] "));

        // Tool call flushes remaining thinking buffer before logging the tool step
        coalescer.push_line(
            r#"{"event":"tool_call","name":"read_file","input":{"path":"ep_01_metadata.json"}}"#,
            "Agy/Pass2",
            &logger,
        );
        let entries_after_tc = logger.buffer().entries();
        assert_eq!(entries_after_tc.len(), 3);
        assert!(entries_after_tc[1].message.starts_with("[Suy nghĩ] "));
        assert_eq!(entries_after_tc[2].level, LogLevel::Step);
        assert!(entries_after_tc[2].message.contains("ep_01_metadata.json"));

        // Feed 30 tiny assistant text tokens -> coalesced into far fewer entries
        for i in 0..30 {
            let line = json!({
                "event": "step_update",
                "step_update": { "text_delta": format!("token_{i:02} ") }
            })
            .to_string();
            coalescer.push_line(&line, "Agy/Pass1", &logger);
        }
        coalescer.flush("Agy/Pass1", &logger);
        let all_entries = logger.buffer().entries();
        let text_entries: Vec<_> = all_entries
            .iter()
            .filter(|e| e.message.starts_with("[Phản hồi] "))
            .collect();
        assert!(!text_entries.is_empty());
        assert!(text_entries.len() <= 3);
    }
}
