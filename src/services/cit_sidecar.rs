use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use anyhow::{anyhow, Context, Result};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::sync::Mutex as AsyncMutex;

use crate::logger::AppLogger;
use crate::models::CitSidecarStatus;
use crate::services::video::{
    build_cit_voice_endpoint, normalize_cit_voice_base_url, CitHealthResponse,
};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Maximum time to wait for the embedded CIT Voice server to become healthy
/// (first launch may download the ONNX model from Hugging Face).
const STARTUP_TIMEOUT: Duration = Duration::from_secs(180);
const HEALTH_POLL_INTERVAL: Duration = Duration::from_millis(1200);

struct ManagedProcess {
    child: Child,
    port: u16,
    base_url: String,
}

static PROCESS_HANDLE: OnceLock<Mutex<Option<ManagedProcess>>> = OnceLock::new();
static LIFECYCLE_LOCK: OnceLock<Arc<AsyncMutex<()>>> = OnceLock::new();

fn process_slot() -> &'static Mutex<Option<ManagedProcess>> {
    PROCESS_HANDLE.get_or_init(|| Mutex::new(None))
}

fn lifecycle_lock() -> &'static Arc<AsyncMutex<()>> {
    LIFECYCLE_LOCK.get_or_init(|| Arc::new(AsyncMutex::new(())))
}

/// Locates the embedded `cit-voice` directory next to the workspace or executable.
pub fn resolve_cit_voice_dir() -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();

    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("cit-voice"));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(exe_dir) = exe.parent() {
            candidates.push(exe_dir.join("cit-voice"));
            if let Some(parent1) = exe_dir.parent() {
                candidates.push(parent1.join("cit-voice"));
                if let Some(parent2) = parent1.parent() {
                    candidates.push(parent2.join("cit-voice"));
                }
            }
        }
    }

    candidates
        .into_iter()
        .find(|dir| dir.join("apps").join("web_stream.py").is_file())
}

/// Locates the Python executable inside `cit-voice/.venv`.
pub fn resolve_cit_voice_python(cit_dir: &Path) -> Option<PathBuf> {
    #[cfg(windows)]
    let rel_candidates = [
        PathBuf::from(".venv").join("Scripts").join("python.exe"),
        PathBuf::from("venv").join("Scripts").join("python.exe"),
    ];
    #[cfg(not(windows))]
    let rel_candidates = [
        PathBuf::from(".venv").join("bin").join("python"),
        PathBuf::from("venv").join("bin").join("python"),
    ];

    rel_candidates
        .into_iter()
        .map(|rel| cit_dir.join(rel))
        .find(|p| p.is_file())
}

/// Returns `true` if the embedded `cit-voice` directory and its `.venv` Python exist.
pub fn is_embedded_available() -> bool {
    resolve_cit_voice_dir()
        .and_then(|dir| resolve_cit_voice_python(&dir))
        .is_some()
}

/// Parses a `cit_voice_url` and returns `(bind_host, port)` ONLY if it targets
/// the local machine (`127.0.0.1`, `localhost`, or `0.0.0.0`).
/// Remote URLs return `None` so we never spawn a local sidecar for a remote server.
pub fn parse_local_sidecar_target(base_url: &str) -> Option<(String, u16)> {
    let normalized = normalize_cit_voice_base_url(base_url);
    let without_scheme = normalized
        .strip_prefix("http://")
        .or_else(|| normalized.strip_prefix("https://"))
        .unwrap_or(&normalized);
    let authority = without_scheme.split('/').next().unwrap_or("").trim();
    if authority.is_empty() {
        return None;
    }

    let (host, port) = if let Some((h, p)) = authority.rsplit_once(':') {
        let parsed_port = p.parse::<u16>().ok()?;
        (h.trim().to_ascii_lowercase(), parsed_port)
    } else {
        (authority.to_ascii_lowercase(), 8001)
    };

    match host.as_str() {
        "127.0.0.1" | "localhost" | "0.0.0.0" => Some(("127.0.0.1".to_string(), port)),
        _ => None,
    }
}

/// Returns current sidecar status based on the managed child process handle.
pub fn current_status() -> CitSidecarStatus {
    let mut guard = process_slot().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(proc_info) = guard.as_mut() {
        match proc_info.child.try_wait() {
            Ok(None) => {
                return CitSidecarStatus::Running {
                    port: proc_info.port,
                    managed: true,
                };
            }
            Ok(Some(_)) | Err(_) => {
                *guard = None;
            }
        }
    }
    if is_embedded_available() {
        CitSidecarStatus::Stopped
    } else {
        CitSidecarStatus::Unavailable(
            "Chưa tìm thấy môi trường cit-voice/.venv trong thư mục ứng dụng.".to_string(),
        )
    }
}

enum HealthProbe {
    Ready,
    Loading(String),
    Unreachable,
}

async fn probe_health(client: &reqwest::Client, base_url: &str) -> HealthProbe {
    let health_url = build_cit_voice_endpoint(base_url, "/health");
    match client.get(&health_url).send().await {
        Ok(resp) if resp.status().is_success() => {
            let body = resp.text().await.unwrap_or_default();
            let parsed: CitHealthResponse = serde_json::from_str(&body).unwrap_or_default();
            if parsed.status.trim().is_empty() || parsed.status.trim().eq_ignore_ascii_case("ok") {
                HealthProbe::Ready
            } else {
                let detail = if parsed.message.trim().is_empty() {
                    parsed.status.trim().to_string()
                } else {
                    parsed.message.trim().to_string()
                };
                HealthProbe::Loading(detail)
            }
        }
        Ok(resp) => HealthProbe::Loading(format!("HTTP {}", resp.status().as_u16())),
        Err(_) => HealthProbe::Unreachable,
    }
}

/// Ensures CIT Voice Studio is reachable and healthy at `base_url`.
///
/// - If already running and healthy (either managed sidecar or external server), returns immediately.
/// - If `base_url` is local (`127.0.0.1` / `localhost`) and unreachable, automatically spawns the
///   embedded `cit-voice` headless FastAPI server (`CREATE_NO_WINDOW`) and waits until `/health`
///   reports `status == "ok"`.
pub async fn ensure_running(
    base_url: &str,
    logger: &AppLogger,
    on_status: impl Fn(CitSidecarStatus),
) -> Result<CitSidecarStatus> {
    let normalized = normalize_cit_voice_base_url(base_url);
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(3))
        .build()
        .context("Không thể tạo HTTP client kiểm tra CIT Voice sidecar")?;

    // Fast-path: already up and ready without acquiring the startup lock.
    if let HealthProbe::Ready = probe_health(&client, &normalized).await {
        let managed_port = {
            let mut guard = process_slot().lock().unwrap_or_else(|e| e.into_inner());
            if let Some(p) = guard.as_mut() {
                if matches!(p.child.try_wait(), Ok(None)) && p.base_url == normalized {
                    Some(p.port)
                } else {
                    None
                }
            } else {
                None
            }
        };
        let port = managed_port
            .or_else(|| parse_local_sidecar_target(&normalized).map(|(_, p)| p))
            .unwrap_or(8001);
        let st = CitSidecarStatus::Running {
            port,
            managed: managed_port.is_some(),
        };
        on_status(st.clone());
        return Ok(st);
    }

    // Serialize startup attempts so concurrent callers never spawn duplicate servers.
    let _guard = lifecycle_lock().lock().await;

    // Re-check after acquiring the lock.
    match probe_health(&client, &normalized).await {
        HealthProbe::Ready => {
            let port = parse_local_sidecar_target(&normalized)
                .map(|(_, p)| p)
                .unwrap_or(8001);
            let managed = {
                let guard = process_slot().lock().unwrap_or_else(|e| e.into_inner());
                guard.is_some()
            };
            let st = CitSidecarStatus::Running { port, managed };
            on_status(st.clone());
            return Ok(st);
        }
        HealthProbe::Loading(detail) => {
            logger.info(
                "CIT/Sidecar",
                format!("CIT Voice Studio đang tải mô hình ({detail}), đang chờ sẵn sàng..."),
            );
            on_status(CitSidecarStatus::Starting);
            wait_until_ready(&client, &normalized, logger, false).await?;
            let port = parse_local_sidecar_target(&normalized)
                .map(|(_, p)| p)
                .unwrap_or(8001);
            let managed = {
                let guard = process_slot().lock().unwrap_or_else(|e| e.into_inner());
                guard.is_some()
            };
            let st = CitSidecarStatus::Running { port, managed };
            on_status(st.clone());
            return Ok(st);
        }
        HealthProbe::Unreachable => {}
    }

    let Some((bind_host, port)) = parse_local_sidecar_target(&normalized) else {
        return Err(anyhow!(
            "Không thể kết nối CIT Voice Studio từ xa tại {normalized}. Chỉ tự động khởi chạy ngầm cho địa chỉ localhost/127.0.0.1."
        ));
    };

    let cit_dir = resolve_cit_voice_dir().ok_or_else(|| {
        let msg = "Không tìm thấy thư mục nhúng 'cit-voice/apps/web_stream.py'.".to_string();
        on_status(CitSidecarStatus::Unavailable(msg.clone()));
        anyhow!(msg)
    })?;

    let python_exe = resolve_cit_voice_python(&cit_dir).ok_or_else(|| {
        let msg = format!(
            "Không tìm thấy Python .venv trong '{}'. Hãy chạy `uv sync --frozen` trong thư mục cit-voice.",
            cit_dir.display()
        );
        on_status(CitSidecarStatus::Unavailable(msg.clone()));
        anyhow!(msg)
    })?;

    // Clean up any stale/exited managed handle before spawning a new one.
    stop_sidecar(None);

    on_status(CitSidecarStatus::Starting);
    logger.step(
        "CIT/Sidecar",
        format!(
            "Đang khởi chạy ngầm CIT Voice Studio tại http://{bind_host}:{port} (headless)..."
        ),
    );

    let mut cmd = Command::new(&python_exe);
    cmd.current_dir(&cit_dir)
        .args([
            "-m",
            "uvicorn",
            "apps.web_stream:app",
            "--host",
            &bind_host,
            "--port",
            &port.to_string(),
            "--ws",
            "none",
            "--log-level",
            "warning",
        ])
        .env("PYTHONUTF8", "1")
        .env("PYTHONIOENCODING", "utf-8")
        .env("PORT", port.to_string())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    #[cfg(windows)]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let mut child = cmd.spawn().with_context(|| {
        format!(
            "Không thể khởi chạy tiến trình CIT Voice Studio bằng '{}'",
            python_exe.display()
        )
    })?;

    // Forward stderr/stdout asynchronously so the pipe buffer never fills up
    // and important model-loading / error messages appear in Live Log.
    if let Some(stdout) = child.stdout.take() {
        let log_clone = logger.clone();
        if let Ok(async_out) = tokio::process::ChildStdout::from_std(stdout) {
            tokio::spawn(async move {
                let mut lines = BufReader::new(async_out).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    let trimmed = line.trim();
                    if !trimmed.is_empty()
                        && (trimmed.contains("ERROR")
                            || trimmed.contains("error")
                            || trimmed.contains("model")
                            || trimmed.contains("Model")
                            || trimmed.contains("Uvicorn"))
                    {
                        log_clone.info("CIT/Sidecar", trimmed.to_string());
                    }
                }
            });
        }
    }

    if let Some(stderr) = child.stderr.take() {
        let log_clone = logger.clone();
        if let Ok(async_err) = tokio::process::ChildStderr::from_std(stderr) {
            tokio::spawn(async move {
                let mut lines = BufReader::new(async_err).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    let trimmed = line.trim();
                    if trimmed.is_empty() {
                        continue;
                    }
                    if trimmed.contains("Traceback")
                        || trimmed.contains("Error")
                        || trimmed.contains("ERROR")
                        || trimmed.contains("Exception")
                    {
                        log_clone.warn("CIT/Sidecar", trimmed.to_string());
                    }
                }
            });
        }
    }

    {
        let mut slot = process_slot().lock().unwrap_or_else(|e| e.into_inner());
        *slot = Some(ManagedProcess {
            child,
            port,
            base_url: normalized.clone(),
        });
    }

    if let Err(err) = wait_until_ready(&client, &normalized, logger, true).await {
        stop_sidecar(Some(logger));
        on_status(CitSidecarStatus::Stopped);
        return Err(err);
    }

    logger.success(
        "CIT/Sidecar",
        format!("CIT Voice Studio chạy ngầm đã sẵn sàng tại {normalized}."),
    );
    let st = CitSidecarStatus::Running {
        port,
        managed: true,
    };
    on_status(st.clone());
    Ok(st)
}

async fn wait_until_ready(
    client: &reqwest::Client,
    base_url: &str,
    logger: &AppLogger,
    check_managed_child: bool,
) -> Result<()> {
    let deadline = Instant::now() + STARTUP_TIMEOUT;
    let mut last_log = Instant::now();

    while Instant::now() < deadline {
        if check_managed_child {
            let exited_status = {
                let mut slot = process_slot().lock().unwrap_or_else(|e| e.into_inner());
                if let Some(proc_info) = slot.as_mut() {
                    proc_info.child.try_wait().ok().flatten()
                } else {
                    return Err(anyhow!("Tiến trình CIT Voice chạy ngầm đã bị dừng."));
                }
            };
            if let Some(status) = exited_status {
                return Err(anyhow!(
                    "Tiến trình CIT Voice chạy ngầm thoát sớm với mã lỗi {status}. Kiểm tra Live Log để xem chi tiết."
                ));
            }
        }

        match probe_health(client, base_url).await {
            HealthProbe::Ready => return Ok(()),
            HealthProbe::Loading(detail) => {
                if last_log.elapsed() >= Duration::from_secs(10) {
                    logger.info(
                        "CIT/Sidecar",
                        format!("Đang chờ CIT Voice Studio nạp mô hình ({detail})..."),
                    );
                    last_log = Instant::now();
                }
            }
            HealthProbe::Unreachable => {
                if last_log.elapsed() >= Duration::from_secs(10) {
                    logger.info(
                        "CIT/Sidecar",
                        "Đang khởi động máy chủ CIT Voice Studio chạy ngầm...",
                    );
                    last_log = Instant::now();
                }
            }
        }

        tokio::time::sleep(HEALTH_POLL_INTERVAL).await;
    }

    Err(anyhow!(
        "Quá thời gian chờ ({}s) khởi động CIT Voice Studio tại {base_url}.",
        STARTUP_TIMEOUT.as_secs()
    ))
}

/// Immediately stops the managed background CIT Voice sidecar process (if running).
/// Safe to call from both async engine tasks and synchronous `eframe::App::on_exit` / `Drop`.
pub fn stop_sidecar(logger: Option<&AppLogger>) -> bool {
    let maybe_proc = {
        let mut slot = process_slot().lock().unwrap_or_else(|e| e.into_inner());
        slot.take()
    };

    let Some(mut proc_info) = maybe_proc else {
        return false;
    };

    let pid = proc_info.child.id();
    let _ = proc_info.child.kill();
    let _ = proc_info.child.wait();

    // On Windows, also terminate any child processes spawned by the Python process tree.
    #[cfg(windows)]
    {
        let mut tk = Command::new("taskkill");
        tk.args(["/PID", &pid.to_string(), "/T", "/F"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW);
        let _ = tk.status();
    }

    if let Some(log) = logger {
        log.info(
            "CIT/Sidecar",
            format!("Đã dừng tiến trình CIT Voice chạy ngầm (PID {pid})."),
        );
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_local_sidecar_target_accepts_localhost_variants_and_rejects_remote() {
        assert_eq!(
            parse_local_sidecar_target("http://127.0.0.1:8001"),
            Some(("127.0.0.1".to_string(), 8001))
        );
        assert_eq!(
            parse_local_sidecar_target("http://localhost:8012/"),
            Some(("127.0.0.1".to_string(), 8012))
        );
        assert_eq!(
            parse_local_sidecar_target(""),
            Some(("127.0.0.1".to_string(), 8001))
        );
        assert_eq!(
            parse_local_sidecar_target("http://192.168.1.50:8001"),
            None
        );
        assert_eq!(
            parse_local_sidecar_target("https://tts.example.com"),
            None
        );
    }
}
