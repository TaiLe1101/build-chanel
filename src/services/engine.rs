use std::collections::HashSet;
#[cfg(test)]
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use anyhow::{anyhow, Result};
use chrono::{Duration as ChronoDuration, Local, NaiveDate, NaiveDateTime, NaiveTime};
use futures_util::StreamExt;
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};
use tokio::sync::{Notify, RwLock};

use crate::logger::AppLogger;
use crate::models::{
    normalize_hh_mm, AiSkill, AppSettings, AutomationState, EngineCommand, EngineEvent, Episode,
    EpisodeStatus, PausedSession, PausedSessionKind, PendingAction, PipelineProgress, PlanRequest,
    SeriesPlan, TikTokPublishMode, TikTokPublishRequest,
};
use crate::services::{
    cit_sidecar, gemini,
    redis_mq::{self, RedisMq},
    tiktok, video, youtube,
};
use crate::storage::{self, Storage};

pub struct EngineHandle {
    pub cmd_tx: UnboundedSender<EngineCommand>,
    pub event_rx: UnboundedReceiver<EngineEvent>,
}

struct SharedState {
    settings: AppSettings,
    plans: Vec<SeriesPlan>,
    storage: Storage,
}

impl SharedState {
    /// Reloads plans from disk so any UI-side edits (e.g. Planner Content Inspector
    /// edits or plan deletions written directly to `Storage`) are picked up before
    /// reading or mutating plan state.
    fn reload_plans_from_storage(&mut self) {
        if let Ok(disk_plans) = self.storage.load_plans() {
            self.plans = disk_plans;
        }
    }

    /// Always reloads AI skills from SQLite (`data/auto_youtube.db`) before calling Gemini so UI edits,
    /// toggles, or local imports are never stale.
    fn load_enabled_skills_from_storage(&self) -> Vec<AiSkill> {
        self.storage
            .load_skills()
            .into_iter()
            .filter(|s| s.enabled)
            .collect()
    }
}

struct BusyGuard {
    flag: Arc<AtomicBool>,
}

impl Drop for BusyGuard {
    fn drop(&mut self) {
        self.flag.store(false, Ordering::SeqCst);
    }
}

struct ActionGuard {
    action: PendingAction,
    tx: UnboundedSender<EngineEvent>,
}

impl ActionGuard {
    fn new(action: PendingAction, tx: UnboundedSender<EngineEvent>) -> Self {
        Self { action, tx }
    }
}

impl Drop for ActionGuard {
    fn drop(&mut self) {
        let _ = self
            .tx
            .send(EngineEvent::ActionFinished(self.action.clone()));
    }
}

/// Spawns the background Tokio automation runtime on a dedicated OS thread.
///
/// Every emitted `EngineEvent` (including every `LogEntry`) automatically triggers
/// `ctx.request_repaint()` so the `eframe` UI updates in real time.
pub fn spawn_engine(
    initial_settings: AppSettings,
    initial_plans: Vec<SeriesPlan>,
    storage: Storage,
    ctx: egui::Context,
    window_hidden: Arc<AtomicBool>,
) -> EngineHandle {
    let (cmd_tx, mut cmd_rx) = mpsc::unbounded_channel::<EngineCommand>();
    let (ui_event_tx, ui_event_rx) = mpsc::unbounded_channel::<EngineEvent>();

    thread::Builder::new()
        .name("auto-youtube-engine".to_string())
        .spawn(move || {
            let rt = tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .worker_threads(4)
                .build()
                .expect("Failed to initialize Tokio runtime for Auto YouTube Studio");

            rt.block_on(async move {
                // Internal event bus that forwards every event to UI and requests repaint
                // only while the window is visible (zero-CPU/GPU 0 FPS when minimized to tray).
                let (internal_tx, mut internal_rx) = mpsc::unbounded_channel::<EngineEvent>();
                let repaint_ctx = ctx.clone();
                let hidden_flag = Arc::clone(&window_hidden);
                tokio::spawn(async move {
                    let mut last_progress: Option<PipelineProgress> = None;
                    while let Some(ev) = internal_rx.recv().await {
                        if let EngineEvent::ProgressUpdated(ref progress) = ev {
                            if last_progress.as_ref() == Some(progress) {
                                continue;
                            }
                            last_progress = Some(progress.clone());
                        }
                        if ui_event_tx.send(ev).is_ok()
                            && !hidden_flag.load(Ordering::SeqCst)
                        {
                            repaint_ctx.request_repaint();
                        }
                    }
                });

                let logger = AppLogger::with_channel(internal_tx.clone());
                let state = Arc::new(RwLock::new(SharedState {
                    settings: initial_settings,
                    plans: initial_plans,
                    storage,
                }));
                let cancel_flag = Arc::new(AtomicBool::new(false));
                let cancel_notify = Arc::new(Notify::new());
                let schedule_notify = Arc::new(Notify::new());
                let is_busy = Arc::new(AtomicBool::new(false));

                logger.info("Engine", "Automation engine đã khởi động và sẵn sàng.");

                // Auto-start embedded headless CIT Voice Studio in the background (non-blocking)
                // when the local `.venv` sidecar is present so voice synthesis is ready immediately.
                {
                    let startup_cit_url = state.read().await.settings.cit_voice_url.clone();
                    let tx = internal_tx.clone();
                    let log = logger.clone();
                    if cit_sidecar::is_embedded_available()
                        && cit_sidecar::parse_local_sidecar_target(&startup_cit_url).is_some()
                    {
                        tokio::spawn(async move {
                            let tx_status = tx.clone();
                            match cit_sidecar::ensure_running(&startup_cit_url, &log, move |st| {
                                let _ = tx_status.send(EngineEvent::CitSidecarStatusChanged(st));
                            })
                            .await
                            {
                                Ok(_) => {
                                    if let Ok((summary, voices)) =
                                        video::test_cit_voice_connection(&startup_cit_url, &log)
                                            .await
                                    {
                                        let _ = tx.send(EngineEvent::CitVoicesUpdated {
                                            voices,
                                            engine_summary: summary,
                                        });
                                    }
                                }
                                Err(err) => {
                                    log.warn(
                                        "CIT/Sidecar",
                                        format!(
                                            "Tự khởi động ngầm CIT Voice Studio chưa thành công (sẽ thử lại khi tạo video): {err}"
                                        ),
                                    );
                                }
                            }
                        });
                    } else {
                        let _ = tx.send(EngineEvent::CitSidecarStatusChanged(
                            cit_sidecar::current_status(),
                        ));
                    }
                }

                while let Some(cmd) = cmd_rx.recv().await {
                    match cmd {
                        EngineCommand::UpdateSettings(new_settings) => {
                            let mut guard = state.write().await;
                            guard.settings = new_settings.clone();
                            match guard.storage.save_settings(&new_settings) {
                                Ok(()) => {
                                    logger.success("Settings", "Đã lưu cấu hình ứng dụng.");
                                    let _ = internal_tx
                                        .send(EngineEvent::SettingsUpdated(new_settings));
                                    schedule_notify.notify_waiters();
                                }
                                Err(err) => {
                                    let msg = format!("Lỗi lưu cấu hình: {err}");
                                    logger.error("Settings", &msg);
                                    emit_notification(&internal_tx, true, msg);
                                }
                            }
                        }

                        EngineCommand::TestGeminiConnection => {
                            let settings = state.read().await.settings.clone();
                            let tx = internal_tx.clone();
                            let log = logger.clone();
                            tokio::spawn(async move {
                                let _action_guard =
                                    ActionGuard::new(PendingAction::TestGemini, tx.clone());
                                match gemini::test_connection(&settings, &log).await {
                                    Ok(msg) => emit_notification(&tx, false, msg),
                                    Err(err) => emit_notification(&tx, true, err.to_string()),
                                }
                            });
                        }

                        EngineCommand::FetchGeminiModels { api_key } => {
                            let st = Arc::clone(&state);
                            let tx = internal_tx.clone();
                            let log = logger.clone();
                            tokio::spawn(async move {
                                let effective_key = if api_key.trim().is_empty() {
                                    st.read().await.settings.gemini_api_key.clone()
                                } else {
                                    api_key
                                };

                                match gemini::fetch_available_models(&effective_key, &log).await {
                                    Ok(cache) => {
                                        let count = cache.models.len();
                                        if let Err(err) =
                                            st.read().await.storage.save_gemini_models(&cache)
                                        {
                                            let msg = format!(
                                                "Tải {count} model thành công nhưng lưu vào SQLite (data/auto_youtube.db) thất bại: {err}"
                                            );
                                            log.error("Storage", &msg);
                                            emit_notification(&tx, true, msg);
                                        } else {
                                            let msg = format!(
                                                "Đã tải {count} model Gemini từ API và lưu vào SQLite (data/auto_youtube.db)."
                                            );
                                            log.success("Storage", &msg);
                                            emit_notification(&tx, false, msg);
                                        }
                                        let _ = tx.send(EngineEvent::GeminiModelsUpdated(cache));
                                    }
                                    Err(err) => {
                                        let msg = format!("Tải danh sách model Gemini thất bại: {err}");
                                        log.error("Gemini", &msg);
                                        emit_notification(&tx, true, msg);
                                    }
                                }
                            });
                        }

                        EngineCommand::TestCitVoiceConnection { base_url } => {
                            let st = Arc::clone(&state);
                            let tx = internal_tx.clone();
                            let log = logger.clone();
                            tokio::spawn(async move {
                                let _action_guard =
                                    ActionGuard::new(PendingAction::TestCitVoice, tx.clone());
                                let effective_url = if base_url.trim().is_empty() {
                                    st.read().await.settings.cit_voice_url.clone()
                                } else {
                                    base_url
                                };
                                let tx_status = tx.clone();
                                if let Err(err) = cit_sidecar::ensure_running(
                                    &effective_url,
                                    &log,
                                    move |status| {
                                        let _ = tx_status
                                            .send(EngineEvent::CitSidecarStatusChanged(status));
                                    },
                                )
                                .await
                                {
                                    let msg = format!("Khởi động CIT Voice Studio thất bại: {err}");
                                    log.error("CIT/Sidecar", &msg);
                                    emit_notification(&tx, true, msg);
                                    return;
                                }
                                match video::test_cit_voice_connection(&effective_url, &log).await {
                                    Ok((summary, voices)) => {
                                        let _ = tx.send(EngineEvent::CitVoicesUpdated {
                                            voices,
                                            engine_summary: summary.clone(),
                                        });
                                        emit_notification(&tx, false, summary);
                                    }
                                    Err(err) => {
                                        let msg = format!("Kiểm tra CIT Voice Studio thất bại: {err}");
                                        log.error("Video/TTS", &msg);
                                        emit_notification(&tx, true, msg);
                                    }
                                }
                            });
                        }

                        EngineCommand::StartCitSidecar { base_url } => {
                            let st = Arc::clone(&state);
                            let tx = internal_tx.clone();
                            let log = logger.clone();
                            tokio::spawn(async move {
                                let _action_guard =
                                    ActionGuard::new(PendingAction::ToggleCitSidecar, tx.clone());
                                let effective_url = if base_url.trim().is_empty() {
                                    st.read().await.settings.cit_voice_url.clone()
                                } else {
                                    base_url
                                };
                                let tx_status = tx.clone();
                                match cit_sidecar::ensure_running(
                                    &effective_url,
                                    &log,
                                    move |status| {
                                        let _ = tx_status
                                            .send(EngineEvent::CitSidecarStatusChanged(status));
                                    },
                                )
                                .await
                                {
                                    Ok(_) => {
                                        if let Ok((summary, voices)) =
                                            video::test_cit_voice_connection(&effective_url, &log)
                                                .await
                                        {
                                            let _ = tx.send(EngineEvent::CitVoicesUpdated {
                                                voices,
                                                engine_summary: summary.clone(),
                                            });
                                            emit_notification(&tx, false, summary);
                                        } else {
                                            emit_notification(
                                                &tx,
                                                false,
                                                "CIT Voice Studio chạy ngầm đã sẵn sàng.".to_string(),
                                            );
                                        }
                                    }
                                    Err(err) => {
                                        let msg = format!(
                                            "Không thể khởi động ngầm CIT Voice Studio: {err}"
                                        );
                                        log.error("CIT/Sidecar", &msg);
                                        emit_notification(&tx, true, msg);
                                    }
                                }
                            });
                        }

                        EngineCommand::StopCitSidecar => {
                            let tx = internal_tx.clone();
                            let log = logger.clone();
                            tokio::spawn(async move {
                                let _action_guard =
                                    ActionGuard::new(PendingAction::ToggleCitSidecar, tx.clone());
                                let stopped = cit_sidecar::stop_sidecar(Some(&log));
                                let _ = tx.send(EngineEvent::CitSidecarStatusChanged(
                                    cit_sidecar::current_status(),
                                ));
                                if stopped {
                                    emit_notification(
                                        &tx,
                                        false,
                                        "Đã tắt tiến trình CIT Voice chạy ngầm để giải phóng RAM."
                                            .to_string(),
                                    );
                                } else {
                                    emit_notification(
                                        &tx,
                                        false,
                                        "Không có tiến trình CIT Voice chạy ngầm nào đang hoạt động."
                                            .to_string(),
                                    );
                                }
                            });
                        }

                        EngineCommand::TestRedisConnection { url, password } => {
                            let st = Arc::clone(&state);
                            let tx = internal_tx.clone();
                            let log = logger.clone();
                            tokio::spawn(async move {
                                let _action_guard =
                                    ActionGuard::new(PendingAction::TestRedis, tx.clone());
                                let effective_url = if url.trim().is_empty() {
                                    st.read().await.settings.redis_url.clone()
                                } else {
                                    url
                                };
                                match redis_mq::test_connection(&effective_url, &password, &log)
                                    .await
                                {
                                    Ok(summary) => emit_notification(&tx, false, summary),
                                    Err(err) => {
                                        let msg = format!("Kiểm tra kết nối Redis thất bại: {err}");
                                        log.error("RedisMQ", &msg);
                                        emit_notification(&tx, true, msg);
                                    }
                                }
                            });
                        }

                        EngineCommand::NotifyScheduleChanged => {
                            schedule_notify.notify_waiters();
                        }

                        EngineCommand::StartYoutubeOAuth => {
                            let st = Arc::clone(&state);
                            let tx = internal_tx.clone();
                            let log = logger.clone();
                            tokio::spawn(async move {
                                let _action_guard =
                                    ActionGuard::new(PendingAction::YoutubeOAuth, tx.clone());
                                let settings = st.read().await.settings.clone();
                                match youtube::authorize_oauth(&settings, &log).await {
                                    Ok((access_token, refresh_token, channel_name)) => {
                                        let updated = {
                                            let mut guard = st.write().await;
                                            guard.settings.youtube_access_token = access_token;
                                            guard.settings.youtube_refresh_token = refresh_token;
                                            guard.settings.youtube_channel_name =
                                                channel_name.clone();
                                            let snapshot = guard.settings.clone();
                                            if let Err(err) =
                                                guard.storage.save_settings(&snapshot)
                                            {
                                                log.error(
                                                    "YouTube/OAuth",
                                                    format!("Lỗi lưu OAuth token: {err}"),
                                                );
                                            }
                                            snapshot
                                        };
                                        let _ = tx.send(EngineEvent::SettingsUpdated(updated));
                                        emit_notification(
                                            &tx,
                                            false,
                                            format!("Đã kết nối kênh YouTube: {channel_name}"),
                                        );
                                    }
                                    Err(err) => {
                                        let msg = format!("Kết nối YouTube thất bại: {err}");
                                        log.error("YouTube/OAuth", &msg);
                                        emit_notification(&tx, true, msg);
                                    }
                                }
                            });
                        }

                        EngineCommand::FetchYouTubePlaylists => {
                            let st = Arc::clone(&state);
                            let tx = internal_tx.clone();
                            let log = logger.clone();
                            tokio::spawn(async move {
                                let _action_guard = ActionGuard::new(
                                    PendingAction::FetchYouTubePlaylists,
                                    tx.clone(),
                                );
                                let settings = st.read().await.settings.clone();
                                match youtube::fetch_playlists(&settings, &log).await {
                                    Ok((playlists, refreshed)) => {
                                        if let Some(new_at) = refreshed {
                                            let updated = {
                                                let mut guard = st.write().await;
                                                guard.settings.youtube_access_token = new_at;
                                                let snap = guard.settings.clone();
                                                let _ = guard.storage.save_settings(&snap);
                                                snap
                                            };
                                            let _ = tx.send(EngineEvent::SettingsUpdated(updated));
                                        }
                                        let count = playlists.len();
                                        let _ = tx
                                            .send(EngineEvent::YouTubePlaylistsUpdated(playlists));
                                        emit_notification(
                                            &tx,
                                            false,
                                            format!("Đã tải {count} YouTube Playlist."),
                                        );
                                    }
                                    Err(err) => {
                                        let msg = format!("{err}");
                                        log.error("YouTube/Playlist", &msg);
                                        emit_notification(&tx, true, msg);
                                    }
                                }
                            });
                        }

                        EngineCommand::StartTikTokOAuth => {
                            let st = Arc::clone(&state);
                            let tx = internal_tx.clone();
                            let log = logger.clone();
                            tokio::spawn(async move {
                                let _action_guard =
                                    ActionGuard::new(PendingAction::TikTokOAuth, tx.clone());
                                let settings = st.read().await.settings.clone();
                                match tiktok::authorize_oauth(&settings, &log).await {
                                    Ok(tokens) => {
                                        let display_name = tokens.display_name.clone();
                                        let updated = {
                                            let mut guard = st.write().await;
                                            guard.settings.tiktok_access_token =
                                                tokens.access_token;
                                            guard.settings.tiktok_refresh_token =
                                                tokens.refresh_token;
                                            guard.settings.tiktok_open_id = tokens.open_id;
                                            guard.settings.tiktok_display_name =
                                                tokens.display_name;
                                            guard.settings.tiktok_avatar_url = tokens.avatar_url;
                                            let snapshot = guard.settings.clone();
                                            if let Err(err) =
                                                guard.storage.save_settings(&snapshot)
                                            {
                                                log.error(
                                                    "TikTok/OAuth",
                                                    format!("Lỗi lưu TikTok OAuth token: {err}"),
                                                );
                                            }
                                            snapshot
                                        };
                                        let _ = tx.send(EngineEvent::SettingsUpdated(updated));
                                        emit_notification(
                                            &tx,
                                            false,
                                            format!("Đã kết nối tài khoản TikTok: {display_name}"),
                                        );
                                    }
                                    Err(err) => {
                                        let msg = format!("Kết nối TikTok thất bại: {err}");
                                        log.error("TikTok/OAuth", &msg);
                                        emit_notification(&tx, true, msg);
                                    }
                                }
                            });
                        }

                        EngineCommand::QueryTikTokCreatorInfo => {
                            let st = Arc::clone(&state);
                            let tx = internal_tx.clone();
                            let log = logger.clone();
                            tokio::spawn(async move {
                                let settings = st.read().await.settings.clone();
                                match tiktok::query_creator_info(&settings, &log).await {
                                    Ok((info, refreshed)) => {
                                        if let Some((new_at, new_rt)) = refreshed {
                                            let updated = {
                                                let mut guard = st.write().await;
                                                guard.settings.tiktok_access_token = new_at;
                                                guard.settings.tiktok_refresh_token = new_rt;
                                                let snapshot = guard.settings.clone();
                                                let _ = guard.storage.save_settings(&snapshot);
                                                snapshot
                                            };
                                            let _ = tx.send(EngineEvent::SettingsUpdated(updated));
                                        }
                                        let _ = tx.send(EngineEvent::TikTokCreatorInfoLoaded(
                                            Ok(info),
                                        ));
                                    }
                                    Err(err) => {
                                        let msg = format!("Tải thông tin TikTok thất bại: {err}");
                                        log.error("TikTok/API", &msg);
                                        let _ = tx.send(EngineEvent::TikTokCreatorInfoLoaded(
                                            Err(msg.clone()),
                                        ));
                                        emit_notification(&tx, true, msg);
                                    }
                                }
                            });
                        }

                        EngineCommand::PublishEpisodeToTikTok(req) => {
                            let st = Arc::clone(&state);
                            let tx = internal_tx.clone();
                            let log = logger.clone();
                            tokio::spawn(async move {
                                let settings = st.read().await.settings.clone();
                                match tiktok::publish_video(&settings, &req, &log).await {
                                    Ok((res, refreshed)) => {
                                        if let Some((new_at, new_rt)) = refreshed {
                                            let updated = {
                                                let mut guard = st.write().await;
                                                guard.settings.tiktok_access_token = new_at;
                                                guard.settings.tiktok_refresh_token = new_rt;
                                                let snapshot = guard.settings.clone();
                                                let _ = guard.storage.save_settings(&snapshot);
                                                snapshot
                                            };
                                            let _ = tx.send(EngineEvent::SettingsUpdated(updated));
                                        }
                                        let ts = Local::now().to_rfc3339();
                                        let pub_id = res.publish_id.clone();
                                        let _ = update_and_persist_episode(
                                            &st,
                                            &tx,
                                            &res.plan_id,
                                            &res.episode_id,
                                            |ep| {
                                                ep.tiktok_publish_id = Some(pub_id);
                                                ep.tiktok_published_at = Some(ts);
                                            },
                                        )
                                        .await;
                                        let msg = format!(
                                            "Đăng TikTok thành công ({}) — {}",
                                            res.mode.label(),
                                            res.status_message
                                        );
                                        let _ = tx.send(EngineEvent::TikTokPublishFinished(
                                            Ok(res),
                                        ));
                                        emit_notification(&tx, false, msg);
                                    }
                                    Err(err) => {
                                        let msg = format!("Đăng TikTok thất bại: {err}");
                                        log.error("TikTok/Upload", &msg);
                                        let _ = tx.send(EngineEvent::TikTokPublishFinished(
                                            Err(msg.clone()),
                                        ));
                                        emit_notification(&tx, true, msg);
                                    }
                                }
                            });
                        }

                        EngineCommand::GeneratePlan(req) => {
                            if is_busy
                                .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
                                .is_err()
                            {
                                let msg = "Hệ thống đang bận xử lý tác vụ khác. Vui lòng chờ hoàn tất.";
                                logger.warn("Planner", msg);
                                let _ = internal_tx
                                    .send(EngineEvent::ActionFinished(PendingAction::GeneratePlan));
                                emit_notification(&internal_tx, true, msg.to_string());
                                continue;
                            }

                            let st = Arc::clone(&state);
                            let tx = internal_tx.clone();
                            let log = logger.clone();
                            let busy_flag = Arc::clone(&is_busy);

                            tokio::spawn(async move {
                                let _guard = BusyGuard { flag: busy_flag };
                                let _action_guard =
                                    ActionGuard::new(PendingAction::GeneratePlan, tx.clone());
                                handle_generate_plan(req, st, tx, log).await;
                            });
                        }

                        EngineCommand::GenerateEpisodeVideo {
                            plan_id,
                            episode_id,
                            dry_run,
                            force_regenerate,
                        } => {
                            if is_busy
                                .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
                                .is_err()
                            {
                                let msg = "Pipeline đang chạy. Hãy tạm dừng trước khi tạo video cho tập này.";
                                logger.warn("Engine", msg);
                                let _ = internal_tx.send(EngineEvent::ActionFinished(
                                    PendingAction::GenerateEpisodeVideo(episode_id),
                                ));
                                emit_notification(&internal_tx, true, msg.to_string());
                                continue;
                            }

                            cancel_flag.store(false, Ordering::SeqCst);
                            let st = Arc::clone(&state);
                            let tx = internal_tx.clone();
                            let log = logger.clone();
                            let cancel = Arc::clone(&cancel_flag);
                            let busy_flag = Arc::clone(&is_busy);
                            let ep_action_id = episode_id.clone();

                            tokio::spawn(async move {
                                let _guard = BusyGuard { flag: busy_flag };
                                let _action_guard = ActionGuard::new(
                                    PendingAction::GenerateEpisodeVideo(ep_action_id),
                                    tx.clone(),
                                );
                                handle_generate_episode_video(
                                    plan_id,
                                    episode_id,
                                    dry_run,
                                    force_regenerate,
                                    st,
                                    tx,
                                    log,
                                    cancel,
                                )
                                .await;
                            });
                        }

                        EngineCommand::RegenerateEpisodeOutline {
                            plan_id,
                            episode_id,
                            dry_run,
                        } => {
                            if is_busy
                                .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
                                .is_err()
                            {
                                let msg = "Pipeline đang chạy. Hãy tạm dừng trước khi sinh lại nội dung cho tập này.";
                                logger.warn("Engine", msg);
                                let _ = internal_tx.send(EngineEvent::ActionFinished(
                                    PendingAction::RegenerateOutline(episode_id),
                                ));
                                emit_notification(&internal_tx, true, msg.to_string());
                                continue;
                            }

                            cancel_flag.store(false, Ordering::SeqCst);
                            let st = Arc::clone(&state);
                            let tx = internal_tx.clone();
                            let log = logger.clone();
                            let busy_flag = Arc::clone(&is_busy);
                            let ep_action_id = episode_id.clone();

                            tokio::spawn(async move {
                                let _guard = BusyGuard { flag: busy_flag };
                                let _action_guard = ActionGuard::new(
                                    PendingAction::RegenerateOutline(ep_action_id),
                                    tx.clone(),
                                );
                                handle_regenerate_episode_outline(
                                    plan_id, episode_id, dry_run, st, tx, log,
                                )
                                .await;
                            });
                        }

                        EngineCommand::RegenerateEpisodeNarration {
                            plan_id,
                            episode_id,
                            dry_run,
                        } => {
                            if is_busy
                                .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
                                .is_err()
                            {
                                let msg = "Pipeline đang chạy. Hãy tạm dừng trước khi sinh lại kịch bản thuyết minh cho tập này.";
                                logger.warn("Engine", msg);
                                let _ = internal_tx.send(EngineEvent::ActionFinished(
                                    PendingAction::RegenerateNarration(episode_id),
                                ));
                                emit_notification(&internal_tx, true, msg.to_string());
                                continue;
                            }

                            cancel_flag.store(false, Ordering::SeqCst);
                            let st = Arc::clone(&state);
                            let tx = internal_tx.clone();
                            let log = logger.clone();
                            let busy_flag = Arc::clone(&is_busy);
                            let ep_action_id = episode_id.clone();

                            tokio::spawn(async move {
                                let _guard = BusyGuard { flag: busy_flag };
                                let _action_guard = ActionGuard::new(
                                    PendingAction::RegenerateNarration(ep_action_id),
                                    tx.clone(),
                                );
                                handle_regenerate_episode_narration(
                                    plan_id, episode_id, dry_run, st, tx, log,
                                )
                                .await;
                            });
                        }

                        EngineCommand::RunSingleEpisode {
                            plan_id,
                            episode_id,
                            dry_run,
                        } => {
                            if is_busy
                                .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
                                .is_err()
                            {
                                let msg = "Pipeline đang chạy. Hãy tạm dừng trước khi chạy tập đơn lẻ.";
                                logger.warn("Engine", msg);
                                let _ = internal_tx.send(EngineEvent::ActionFinished(
                                    PendingAction::RunSingleEpisode(episode_id),
                                ));
                                emit_notification(&internal_tx, true, msg.to_string());
                                continue;
                            }

                            cancel_flag.store(false, Ordering::SeqCst);
                            let st = Arc::clone(&state);
                            let tx = internal_tx.clone();
                            let log = logger.clone();
                            let cancel = Arc::clone(&cancel_flag);
                            let busy_flag = Arc::clone(&is_busy);
                            let ep_action_id = episode_id.clone();

                            tokio::spawn(async move {
                                let _guard = BusyGuard { flag: busy_flag };
                                let _action_guard = ActionGuard::new(
                                    PendingAction::RunSingleEpisode(ep_action_id),
                                    tx.clone(),
                                );
                                handle_run_single_episode(
                                    plan_id, episode_id, dry_run, st, tx, log, cancel,
                                )
                                .await;
                            });
                        }

                        EngineCommand::StartAutomation { plan_id, dry_run } => {
                            if is_busy
                                .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
                                .is_err()
                            {
                                let msg = "Automation đang chạy rồi.";
                                logger.warn("Engine", msg);
                                let _ = internal_tx.send(EngineEvent::ActionFinished(
                                    PendingAction::StartAutomation,
                                ));
                                emit_notification(&internal_tx, true, msg.to_string());
                                continue;
                            }

                            cancel_flag.store(false, Ordering::SeqCst);
                            let st = Arc::clone(&state);
                            let tx = internal_tx.clone();
                            let log = logger.clone();
                            let cancel = Arc::clone(&cancel_flag);
                            let cancel_sig = Arc::clone(&cancel_notify);
                            let sched_sig = Arc::clone(&schedule_notify);
                            let busy_flag = Arc::clone(&is_busy);

                            tokio::spawn(async move {
                                let _guard = BusyGuard { flag: busy_flag };
                                let _action_guard = ActionGuard::new(
                                    PendingAction::StartAutomation,
                                    tx.clone(),
                                );
                                handle_automation_loop(
                                    plan_id, dry_run, st, tx, log, cancel, cancel_sig, sched_sig,
                                )
                                .await;
                            });
                        }

                        EngineCommand::PauseAutomation => {
                            cancel_flag.store(true, Ordering::SeqCst);
                            cancel_notify.notify_waiters();
                            logger.warn(
                                "Engine",
                                "Đã gửi tín hiệu tạm dừng. Pipeline sẽ dừng ngay sau slide/bước hiện tại và giữ lại cache giọng đọc.",
                            );
                            if is_busy.load(Ordering::SeqCst) {
                                emit_progress(
                                    &internal_tx,
                                    None,
                                    "Đang tạm dừng...",
                                    0.0,
                                    AutomationState::Paused,
                                );
                            }
                        }

                        EngineCommand::ResumePaused => {
                            let maybe_session = state.read().await.storage.load_paused_session();
                            let Some(session) = maybe_session else {
                                let _ = internal_tx.send(EngineEvent::ActionFinished(
                                    PendingAction::ResumePaused,
                                ));
                                let _ = internal_tx.send(EngineEvent::PausedSessionUpdated(None));
                                emit_notification(
                                    &internal_tx,
                                    true,
                                    "Không có phiên tạm dừng nào để tiếp tục.".to_string(),
                                );
                                continue;
                            };

                            if is_busy
                                .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
                                .is_err()
                            {
                                let msg = "Pipeline đang chạy. Vui lòng chờ hoặc tạm dừng trước khi tiếp tục phiên khác.";
                                logger.warn("Engine", msg);
                                let _ = internal_tx.send(EngineEvent::ActionFinished(
                                    PendingAction::ResumePaused,
                                ));
                                emit_notification(&internal_tx, true, msg.to_string());
                                continue;
                            }

                            cancel_flag.store(false, Ordering::SeqCst);
                            persist_paused_session(&state, &internal_tx, None).await;

                            let st = Arc::clone(&state);
                            let tx = internal_tx.clone();
                            let log = logger.clone();
                            let cancel = Arc::clone(&cancel_flag);
                            let cancel_sig = Arc::clone(&cancel_notify);
                            let sched_sig = Arc::clone(&schedule_notify);
                            let busy_flag = Arc::clone(&is_busy);

                            tokio::spawn(async move {
                                let _guard = BusyGuard { flag: busy_flag };
                                let _action_guard = ActionGuard::new(
                                    PendingAction::ResumePaused,
                                    tx.clone(),
                                );
                                log.step(
                                    "Engine",
                                    format!(
                                        "Tiếp tục phiên đã tạm dừng tại Tập #{:02} ({})...",
                                        session.episode_index, session.stage_label
                                    ),
                                );
                                match session.kind {
                                    PausedSessionKind::Automation => {
                                        handle_automation_loop(
                                            session.plan_id,
                                            session.dry_run,
                                            st,
                                            tx,
                                            log,
                                            cancel,
                                            cancel_sig,
                                            sched_sig,
                                        )
                                        .await;
                                    }
                                    PausedSessionKind::SingleEpisode => {
                                        handle_run_single_episode(
                                            session.plan_id,
                                            session.episode_id,
                                            session.dry_run,
                                            st,
                                            tx,
                                            log,
                                            cancel,
                                        )
                                        .await;
                                    }
                                }
                            });
                        }

                        EngineCommand::ClearPaused => {
                            persist_paused_session(&state, &internal_tx, None).await;
                            logger.info("Engine", "Đã hủy phiên tạm dừng đã lưu.");
                        }

                        EngineCommand::ImportSkillFromUrl { url } => {
                            let st = Arc::clone(&state);
                            let tx = internal_tx.clone();
                            let log = logger.clone();
                            tokio::spawn(async move {
                                let _action_guard =
                                    ActionGuard::new(PendingAction::ImportSkill, tx.clone());
                                handle_import_skill_from_url(url, st, tx, log).await;
                            });
                        }
                    }
                }

                // Ensure the managed CIT Voice sidecar is terminated when the engine shuts down.
                cit_sidecar::stop_sidecar(Some(&logger));
            });
        })
        .expect("Failed to spawn Auto YouTube Studio engine thread");

    EngineHandle {
        cmd_tx,
        event_rx: ui_event_rx,
    }
}

async fn handle_generate_plan(
    req: PlanRequest,
    state: Arc<RwLock<SharedState>>,
    tx: UnboundedSender<EngineEvent>,
    logger: AppLogger,
) {
    emit_progress(
        &tx,
        None,
        "Đang gọi Gemini tạo kế hoạch series...",
        0.2,
        AutomationState::GeneratingPlan,
    );

    let (settings, active_skills) = {
        let guard = state.read().await;
        (
            guard.settings.clone(),
            guard.load_enabled_skills_from_storage(),
        )
    };
    match gemini::generate_series_plan(&settings, &req, &active_skills, &logger).await {
        Ok(plan) => {
            {
                let mut guard = state.write().await;
                guard.reload_plans_from_storage();
                if let Some(existing) = guard.plans.iter_mut().find(|p| p.id == plan.id) {
                    *existing = plan.clone();
                } else {
                    guard.plans.push(plan.clone());
                }
                if let Err(err) = guard.storage.upsert_plan(&plan) {
                    logger.error("Storage", format!("Lỗi lưu SeriesPlan: {err}"));
                }
            }

            let ep_count = plan.episodes.len();
            let name = plan.name.clone();
            let _ = tx.send(EngineEvent::PlanGenerated(plan));
            emit_progress(
                &tx,
                None,
                format!("Đã tạo xong kế hoạch ({ep_count} tập)"),
                1.0,
                AutomationState::Idle,
            );
            emit_notification(
                &tx,
                false,
                format!("Tạo kế hoạch '{name}' thành công với {ep_count} tập!"),
            );
        }
        Err(err) => {
            let msg = format!("Tạo kế hoạch thất bại: {err}");
            logger.error("Planner", &msg);
            emit_progress(
                &tx,
                None,
                "Tạo kế hoạch thất bại",
                0.0,
                AutomationState::Error(msg.clone()),
            );
            emit_notification(&tx, true, msg);
        }
    }
}

async fn handle_regenerate_episode_outline(
    plan_id: String,
    episode_id: String,
    dry_run: bool,
    state: Arc<RwLock<SharedState>>,
    tx: UnboundedSender<EngineEvent>,
    logger: AppLogger,
) {
    let (settings, plan_snapshot, ep_snapshot, active_skills) = {
        let mut guard = state.write().await;
        guard.reload_plans_from_storage();
        let Some(plan) = guard.plans.iter().find(|p| p.id == plan_id).cloned() else {
            let msg = format!("Không tìm thấy kế hoạch ID '{plan_id}'.");
            logger.error("Engine", &msg);
            emit_progress(
                &tx,
                None,
                "Lỗi sinh lại nội dung",
                0.0,
                AutomationState::Error(msg.clone()),
            );
            emit_notification(&tx, true, msg);
            return;
        };
        let Some(ep) = plan.episodes.iter().find(|e| e.id == episode_id).cloned() else {
            let msg = format!("Không tìm thấy tập ID '{episode_id}'.");
            logger.error("Engine", &msg);
            emit_progress(
                &tx,
                None,
                "Lỗi sinh lại nội dung",
                0.0,
                AutomationState::Error(msg.clone()),
            );
            emit_notification(&tx, true, msg);
            return;
        };
        let active_skills = guard.load_enabled_skills_from_storage();
        (guard.settings.clone(), plan, ep, active_skills)
    };

    let ep_index = ep_snapshot.index;
    let restored_status = match ep_snapshot.status {
        EpisodeStatus::Published => EpisodeStatus::Published,
        EpisodeStatus::VideoReady => EpisodeStatus::VideoReady,
        _ => EpisodeStatus::Planned,
    };

    logger.step(
        "Engine",
        format!(
            "Bắt đầu sinh lại nội dung (Content Outline) cho Tập #{ep_index:02} (dry_run={})...",
            if dry_run { "ON" } else { "OFF" }
        ),
    );

    if let Err(err) = update_and_persist_episode(&state, &tx, &plan_id, &episode_id, |ep| {
        ep.status = EpisodeStatus::GeneratingScript;
        ep.error_message = None;
    })
    .await
    {
        let msg = format!("Không thể cập nhật trạng thái Tập #{ep_index:02}: {err}");
        logger.error("Engine", &msg);
        emit_progress(
            &tx,
            Some(ep_index),
            "Lỗi sinh lại nội dung",
            0.0,
            AutomationState::Error(msg.clone()),
        );
        emit_notification(&tx, true, msg);
        return;
    }

    emit_progress(
        &tx,
        Some(ep_index),
        format!("Tập #{ep_index:02}: Đang gọi AI sinh lại nội dung (Content Outline)..."),
        0.25,
        AutomationState::Running,
    );

    let outline = if dry_run && !settings.has_gemini_configured() {
        logger.warn(
            "Pipeline",
            format!(
                "[DRY RUN] Chưa cấu hình Gemini AI (API Key / CLI) — sinh lại dàn ý mẫu cho Tập #{ep_index:02}."
            ),
        );
        gemini::build_sample_episode_outline(&plan_snapshot, &ep_snapshot)
    } else {
        match gemini::generate_episode_outline(
            &settings,
            &plan_snapshot,
            &ep_snapshot,
            &active_skills,
            &logger,
        )
        .await
        {
            Ok(res) => res,
            Err(err) => {
                let msg = format!(
                    "Sinh lại nội dung (Content Outline) Tập #{ep_index:02} thất bại: {err}"
                );
                mark_episode_failed(&state, &tx, &plan_id, &episode_id, &err.to_string()).await;
                logger.error("Engine", &msg);
                emit_progress(
                    &tx,
                    Some(ep_index),
                    "Lỗi sinh lại nội dung",
                    0.0,
                    AutomationState::Error(msg.clone()),
                );
                emit_notification(&tx, true, msg);
                return;
            }
        }
    };

    if let Err(err) = update_and_persist_episode(&state, &tx, &plan_id, &episode_id, |ep| {
        if !outline.title.trim().is_empty() {
            ep.title = outline.title.clone();
        }
        if !outline.description.trim().is_empty() {
            ep.description = outline.description.clone();
        }
        if !outline.tags.is_empty() {
            ep.tags = outline.tags.clone();
        }
        if !outline.content_outline.trim().is_empty() {
            ep.content_outline = outline.content_outline.clone();
        }
        // Strictly preserve existing narration_script & slides!
        ep.error_message = None;
        ep.status = restored_status;
    })
    .await
    {
        let msg = format!("Lỗi lưu nội dung mới cho Tập #{ep_index:02}: {err}");
        logger.error("Storage", &msg);
        emit_progress(
            &tx,
            Some(ep_index),
            "Lỗi lưu nội dung",
            0.0,
            AutomationState::Error(msg.clone()),
        );
        emit_notification(&tx, true, msg);
        return;
    }

    logger.success(
        "Engine",
        format!(
            "Đã sinh lại nội dung (Content Outline) cho Tập #{ep_index:02} (giữ nguyên kịch bản thuyết minh)."
        ),
    );
    emit_progress(
        &tx,
        Some(ep_index),
        format!("Đã sinh lại nội dung Tập #{ep_index:02}"),
        1.0,
        AutomationState::Idle,
    );
    emit_notification(
        &tx,
        false,
        format!("Đã sinh lại nội dung (Content Outline) cho Tập #{ep_index:02}"),
    );
}

async fn handle_regenerate_episode_narration(
    plan_id: String,
    episode_id: String,
    dry_run: bool,
    state: Arc<RwLock<SharedState>>,
    tx: UnboundedSender<EngineEvent>,
    logger: AppLogger,
) {
    let (settings, plan_snapshot, ep_snapshot, active_skills) = {
        let mut guard = state.write().await;
        guard.reload_plans_from_storage();
        let Some(plan) = guard.plans.iter().find(|p| p.id == plan_id).cloned() else {
            let msg = format!("Không tìm thấy kế hoạch ID '{plan_id}'.");
            logger.error("Engine", &msg);
            emit_progress(
                &tx,
                None,
                "Lỗi sinh lại kịch bản",
                0.0,
                AutomationState::Error(msg.clone()),
            );
            emit_notification(&tx, true, msg);
            return;
        };
        let Some(ep) = plan.episodes.iter().find(|e| e.id == episode_id).cloned() else {
            let msg = format!("Không tìm thấy tập ID '{episode_id}'.");
            logger.error("Engine", &msg);
            emit_progress(
                &tx,
                None,
                "Lỗi sinh lại kịch bản",
                0.0,
                AutomationState::Error(msg.clone()),
            );
            emit_notification(&tx, true, msg);
            return;
        };
        let active_skills = guard.load_enabled_skills_from_storage();
        (guard.settings.clone(), plan, ep, active_skills)
    };

    let ep_index = ep_snapshot.index;
    let restored_status = match ep_snapshot.status {
        EpisodeStatus::Published => EpisodeStatus::Published,
        EpisodeStatus::VideoReady => EpisodeStatus::VideoReady,
        _ => EpisodeStatus::Planned,
    };

    logger.step(
        "Engine",
        format!(
            "Bắt đầu sinh lại kịch bản thuyết minh & slides cho Tập #{ep_index:02} (dry_run={})...",
            if dry_run { "ON" } else { "OFF" }
        ),
    );

    if let Err(err) = update_and_persist_episode(&state, &tx, &plan_id, &episode_id, |ep| {
        ep.status = EpisodeStatus::GeneratingScript;
        ep.error_message = None;
    })
    .await
    {
        let msg = format!("Không thể cập nhật trạng thái Tập #{ep_index:02}: {err}");
        logger.error("Engine", &msg);
        emit_progress(
            &tx,
            Some(ep_index),
            "Lỗi sinh lại kịch bản",
            0.0,
            AutomationState::Error(msg.clone()),
        );
        emit_notification(&tx, true, msg);
        return;
    }

    emit_progress(
        &tx,
        Some(ep_index),
        format!("Tập #{ep_index:02}: Đang gọi AI sinh lại kịch bản thuyết minh..."),
        0.25,
        AutomationState::Running,
    );

    let script = if dry_run && !settings.has_gemini_configured() {
        logger.warn(
            "Pipeline",
            format!(
                "[DRY RUN] Chưa cấu hình Gemini AI (API Key / CLI) — sinh lại kịch bản mẫu cho Tập #{ep_index:02}."
            ),
        );
        gemini::build_sample_episode_script(&plan_snapshot, &ep_snapshot)
    } else {
        match gemini::generate_episode_script(
            &settings,
            &plan_snapshot,
            &ep_snapshot,
            &active_skills,
            &logger,
        )
        .await
        {
            Ok(s) => s,
            Err(err) => {
                let msg = format!("Sinh lại kịch bản thuyết minh Tập #{ep_index:02} thất bại: {err}");
                mark_episode_failed(&state, &tx, &plan_id, &episode_id, &err.to_string()).await;
                logger.error("Engine", &msg);
                emit_progress(
                    &tx,
                    Some(ep_index),
                    "Lỗi sinh lại kịch bản",
                    0.0,
                    AutomationState::Error(msg.clone()),
                );
                emit_notification(&tx, true, msg);
                return;
            }
        }
    };

    if let Err(err) = update_and_persist_episode(&state, &tx, &plan_id, &episode_id, |ep| {
        // Strictly preserve content_outline; update narration_script & slides
        ep.narration_script = script.narration_script.clone();
        ep.slides = script.slides.clone();
        ep.error_message = None;
        ep.status = restored_status;
    })
    .await
    {
        let msg = format!("Lỗi lưu kịch bản thuyết minh mới cho Tập #{ep_index:02}: {err}");
        logger.error("Storage", &msg);
        emit_progress(
            &tx,
            Some(ep_index),
            "Lỗi lưu kịch bản",
            0.0,
            AutomationState::Error(msg.clone()),
        );
        emit_notification(&tx, true, msg);
        return;
    }

    let ep_after_regen = {
        let guard = state.read().await;
        guard
            .plans
            .iter()
            .find(|p| p.id == plan_id)
            .and_then(|p| p.episodes.iter().find(|e| e.id == episode_id))
            .cloned()
            .unwrap_or_else(|| ep_snapshot.clone())
    };

    match video::write_episode_metadata_json(
        &settings,
        &plan_id,
        &ep_after_regen,
        &script,
        None,
        None,
        None,
        None,
    ) {
        Ok(meta_path) => {
            logger.info(
                "Pipeline",
                format!(
                    "Tập #{ep_index:02}: Đã cập nhật metadata JSON tại '{}'.",
                    meta_path.display()
                ),
            );
        }
        Err(err) => {
            logger.warn(
                "Pipeline",
                format!(
                    "Tập #{ep_index:02}: Không thể ghi metadata JSON sau khi sinh lại kịch bản: {err}"
                ),
            );
        }
    }

    logger.success(
        "Engine",
        format!(
            "Đã sinh lại kịch bản thuyết minh cho Tập #{ep_index:02} ({} slides).",
            script.slides.len()
        ),
    );
    emit_progress(
        &tx,
        Some(ep_index),
        format!("Đã sinh lại kịch bản Tập #{ep_index:02}"),
        1.0,
        AutomationState::Idle,
    );
    emit_notification(
        &tx,
        false,
        format!("Đã sinh lại kịch bản thuyết minh cho Tập #{ep_index:02}"),
    );
}

async fn handle_generate_episode_video(
    plan_id: String,
    episode_id: String,
    dry_run: bool,
    force_regenerate: bool,
    state: Arc<RwLock<SharedState>>,
    tx: UnboundedSender<EngineEvent>,
    logger: AppLogger,
    cancel_flag: Arc<AtomicBool>,
) {
    logger.step(
        "Engine",
        format!(
            "Bắt đầu tạo video xem trước cho 1 tập (chỉ tạo kịch bản + render, không tự đăng; dry_run={}, force_regenerate={})...",
            if dry_run { "ON" } else { "OFF" },
            if force_regenerate { "YES" } else { "NO" }
        ),
    );

    match execute_episode_pipeline(
        &plan_id,
        &episode_id,
        dry_run,
        PipelineMode::GenerateVideoOnly { force_regenerate },
        &state,
        &tx,
        &logger,
        &cancel_flag,
    )
    .await
    {
        Ok(EpisodeOutcome::VideoReady(ep_index)) => {
            emit_progress(
                &tx,
                Some(ep_index),
                format!("Đã tạo xong video Tập #{ep_index}!"),
                1.0,
                AutomationState::Idle,
            );
            emit_notification(
                &tx,
                false,
                format!(
                    "Đã tạo xong video Tập #{ep_index} — bạn có thể bấm Xem video để kiểm tra trước khi đăng!"
                ),
            );
        }
        Ok(EpisodeOutcome::Published(ep_index)) => {
            emit_progress(
                &tx,
                Some(ep_index),
                format!("Hoàn tất Tập #{ep_index}!"),
                1.0,
                AutomationState::Completed,
            );
        }
        Ok(EpisodeOutcome::Paused(ep_index, stage_label)) => {
            // Single-video preview stops completely (no Resume session),
            // while preserving per-slide TTS cache on disk for fast retry.
            persist_paused_session(&state, &tx, None).await;
            logger.warn(
                "Engine",
                format!(
                    "Đã dừng tạo video Tập #{ep_index} tại bước {stage_label}. Các slide giọng đọc đã tạo vẫn được lưu cache để lần sau không cần đọc lại."
                ),
            );
            emit_progress(
                &tx,
                Some(ep_index),
                format!("Đã dừng tạo video Tập #{ep_index} (audio đã cache)"),
                0.0,
                AutomationState::Idle,
            );
            emit_notification(
                &tx,
                false,
                format!(
                    "Đã dừng tạo video Tập #{ep_index} ({stage_label}). Giọng đọc đã tạo vẫn được giữ trong cache."
                ),
            );
        }
        Err(err) => {
            let msg = format!("Tạo video thất bại: {err}");
            logger.error("Engine", &msg);
            emit_progress(
                &tx,
                None,
                "Lỗi tạo video",
                0.0,
                AutomationState::Error(msg.clone()),
            );
            emit_notification(&tx, true, msg);
        }
    }
}

async fn handle_run_single_episode(
    plan_id: String,
    episode_id: String,
    dry_run: bool,
    state: Arc<RwLock<SharedState>>,
    tx: UnboundedSender<EngineEvent>,
    logger: AppLogger,
    cancel_flag: Arc<AtomicBool>,
) {
    logger.step(
        "Engine",
        format!(
            "Bắt đầu chạy pipeline cho 1 tập (dry_run={})...",
            if dry_run { "ON" } else { "OFF" }
        ),
    );

    match execute_episode_pipeline(
        &plan_id,
        &episode_id,
        dry_run,
        PipelineMode::FullOrUploadExisting,
        &state,
        &tx,
        &logger,
        &cancel_flag,
    )
    .await
    {
        Ok(EpisodeOutcome::Published(ep_index)) => {
            persist_paused_session(&state, &tx, None).await;
            emit_progress(
                &tx,
                Some(ep_index),
                format!("Hoàn tất Tập #{ep_index}!"),
                1.0,
                AutomationState::Completed,
            );
            emit_notification(&tx, false, format!("Tập #{ep_index} đã hoàn tất pipeline!"));
        }
        Ok(EpisodeOutcome::VideoReady(ep_index)) => {
            persist_paused_session(&state, &tx, None).await;
            emit_progress(
                &tx,
                Some(ep_index),
                format!("Đã tạo xong video Tập #{ep_index}!"),
                1.0,
                AutomationState::Idle,
            );
        }
        Ok(EpisodeOutcome::Paused(ep_index, stage_label)) => {
            let session = PausedSession {
                plan_id: plan_id.clone(),
                episode_id: episode_id.clone(),
                episode_index: ep_index,
                kind: PausedSessionKind::SingleEpisode,
                stage_label: stage_label.clone(),
                dry_run,
                paused_at: Local::now().format("%H:%M:%S %d/%m/%Y").to_string(),
            };
            persist_paused_session(&state, &tx, Some(session)).await;
            emit_progress(
                &tx,
                Some(ep_index),
                format!("Đã tạm dừng Tập #{ep_index} ({stage_label})"),
                0.0,
                AutomationState::Paused,
            );
        }
        Err(err) => {
            let msg = format!("Chạy tập thất bại: {err}");
            logger.error("Engine", &msg);
            emit_progress(
                &tx,
                None,
                "Lỗi thực thi tập",
                0.0,
                AutomationState::Error(msg.clone()),
            );
            emit_notification(&tx, true, msg);
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DueEpisodeDecision {
    Due(String),
    WaitingForSchedule {
        next_episode_index: usize,
        next_scheduled_at: String,
        reason: String,
    },
    AllCompleted,
}

fn parse_episode_scheduled_dt(ep: &Episode, fallback_date: NaiveDate) -> NaiveDateTime {
    let raw_date = ep.scheduled_date.trim();
    let date = if raw_date.is_empty() {
        fallback_date
    } else {
        NaiveDate::parse_from_str(raw_date, "%Y-%m-%d").unwrap_or(fallback_date)
    };
    let time = normalize_hh_mm(&ep.scheduled_time)
        .and_then(|t| NaiveTime::parse_from_str(&t, "%H:%M").ok())
        .unwrap_or_else(|| NaiveTime::from_hms_opt(0, 0, 0).expect("00:00 is valid"));
    NaiveDateTime::new(date, time)
}

/// Evaluates which episode (if any) is due to be generated & published at `now`.
///
/// Just-In-Time (JIT) date + time scheduling invariant:
/// - Only episodes with status `Planned`, `VideoReady`, or `Failed` whose
///   `scheduled_date + scheduled_time <= now` (blank/unparseable `scheduled_date` defaults to
///   `now.date()`, blank/invalid `scheduled_time` defaults to `00:00`) are eligible.
/// - Never exceeds `plan.request.episodes_per_day.max(1)` published episodes on `now.date()`.
/// - Episodes scheduled later today or on future dates return `WaitingForSchedule` so AI tokens
///   and video rendering resources are never spent ahead of schedule.
pub fn select_next_due_episode(plan: &SeriesPlan, now: NaiveDateTime) -> DueEpisodeDecision {
    let mut pending: Vec<&Episode> = plan
        .episodes
        .iter()
        .filter(|e| {
            matches!(
                e.status,
                EpisodeStatus::Planned | EpisodeStatus::VideoReady | EpisodeStatus::Failed
            )
        })
        .collect();

    if pending.is_empty() {
        return DueEpisodeDecision::AllCompleted;
    }

    pending.sort_by_key(|e| e.index);

    let today = now.date();
    let today_str = today.format("%Y-%m-%d").to_string();
    let daily_limit = plan.request.episodes_per_day.max(1) as usize;

    let published_today = plan
        .episodes
        .iter()
        .filter(|ep| {
            if ep.status != EpisodeStatus::Published {
                return false;
            }
            let published_on_today = ep
                .published_at
                .as_deref()
                .and_then(|ts| ts.get(..10))
                .map(|d| d == today_str)
                .unwrap_or(false);
            let scheduled_on_today = ep.scheduled_date.trim() == today_str;
            published_on_today || scheduled_on_today
        })
        .count();

    if published_today >= daily_limit {
        let next_ep = pending[0];
        let next_dt = parse_episode_scheduled_dt(next_ep, today);
        let next_scheduled_at = next_dt.format("%Y-%m-%d %H:%M").to_string();
        return DueEpisodeDecision::WaitingForSchedule {
            next_episode_index: next_ep.index,
            next_scheduled_at,
            reason: format!(
                "Hôm nay đã xuất bản {published_today}/{daily_limit} tập theo giới hạn tần suất"
            ),
        };
    }

    // Check for any pending episode whose scheduled date+time <= now in episode order.
    for ep in &pending {
        let scheduled_dt = parse_episode_scheduled_dt(ep, today);
        if scheduled_dt <= now {
            return DueEpisodeDecision::Due(ep.id.clone());
        }
    }

    // All remaining pending episodes are scheduled later today or on a future date — pick the soonest.
    let soonest = pending
        .iter()
        .min_by_key(|ep| (parse_episode_scheduled_dt(ep, today), ep.index))
        .copied()
        .unwrap_or(pending[0]);

    let soonest_dt = parse_episode_scheduled_dt(soonest, today);
    let next_scheduled_at = soonest_dt.format("%Y-%m-%d %H:%M").to_string();
    let reason = if soonest_dt.date() == today {
        format!(
            "Chưa đến giờ đăng dự kiến {} (hiện tại {})",
            soonest_dt.format("%H:%M"),
            now.format("%H:%M")
        )
    } else {
        format!(
            "Lịch đăng dự kiến là {} (hiện tại {})",
            next_scheduled_at,
            now.format("%Y-%m-%d %H:%M")
        )
    };

    DueEpisodeDecision::WaitingForSchedule {
        next_episode_index: soonest.index,
        next_scheduled_at,
        reason,
    }
}

/// Computes the exact sleep duration until the next eligible episode can run,
/// avoiding fixed-interval polling while respecting both `scheduled_date + scheduled_time`
/// and the daily `episodes_per_day` cap.
pub fn compute_exact_wait_duration(
    plan: &SeriesPlan,
    now: NaiveDateTime,
    redis_next_ts: Option<i64>,
) -> Duration {
    const MAX_SLEEP_SECS: u64 = 12 * 3600; // Re-sync at least twice a day to guard against clock/DST drift.

    let today = now.date();
    let today_str = today.format("%Y-%m-%d").to_string();
    let daily_limit = plan.request.episodes_per_day.max(1) as usize;

    let published_today = plan
        .episodes
        .iter()
        .filter(|ep| {
            if ep.status != EpisodeStatus::Published {
                return false;
            }
            let published_on_today = ep
                .published_at
                .as_deref()
                .and_then(|ts| ts.get(..10))
                .map(|d| d == today_str)
                .unwrap_or(false);
            let scheduled_on_today = ep.scheduled_date.trim() == today_str;
            published_on_today || scheduled_on_today
        })
        .count();

    let soonest_pending_dt = plan
        .episodes
        .iter()
        .filter(|e| {
            matches!(
                e.status,
                EpisodeStatus::Planned | EpisodeStatus::VideoReady | EpisodeStatus::Failed
            )
        })
        .map(|ep| parse_episode_scheduled_dt(ep, today))
        .min();

    let local_target_dt = if published_today >= daily_limit {
        let tomorrow_start = NaiveDateTime::new(
            today + ChronoDuration::days(1),
            NaiveTime::from_hms_opt(0, 0, 1).expect("00:00:01 is valid"),
        );
        match soonest_pending_dt {
            Some(dt) if dt > tomorrow_start => dt,
            _ => tomorrow_start,
        }
    } else if let Some(dt) = soonest_pending_dt {
        dt
    } else {
        return Duration::from_secs(60);
    };

    let local_wait_secs = local_target_dt
        .signed_duration_since(now)
        .num_seconds()
        .max(0) as u64;

    // When daily cap is NOT reached and Redis ZSET reports an exact next timestamp,
    // honor the earlier of the two (or Redis's exact delay + 1s buffer).
    let effective_secs = if published_today < daily_limit {
        if let Some(next_ts) = redis_next_ts {
            let now_ts = redis_mq::local_naive_to_utc_timestamp(now);
            let redis_wait = (next_ts - now_ts).max(0) as u64;
            redis_wait.min(local_wait_secs)
        } else {
            local_wait_secs
        }
    } else {
        local_wait_secs
    };

    // Add 1 second safety margin so wall-clock is guaranteed >= scheduled_dt on wakeup.
    Duration::from_secs((effective_secs.saturating_add(1)).clamp(1, MAX_SLEEP_SECS))
}

fn format_wait_duration_vi(dur: Duration) -> String {
    let total = dur.as_secs();
    let hours = total / 3600;
    let mins = (total % 3600) / 60;
    let secs = total % 60;
    if hours > 0 {
        format!("{hours} giờ {mins:02} phút")
    } else if mins > 0 {
        format!("{mins} phút {secs:02} giây")
    } else {
        format!("{secs} giây")
    }
}

async fn handle_automation_loop(
    plan_id: String,
    dry_run: bool,
    state: Arc<RwLock<SharedState>>,
    tx: UnboundedSender<EngineEvent>,
    logger: AppLogger,
    cancel_flag: Arc<AtomicBool>,
    cancel_notify: Arc<Notify>,
    schedule_notify: Arc<Notify>,
) {
    logger.step(
        "Engine",
        format!(
            "Bắt đầu Automation theo lịch ngày (Just-in-Time, chế độ: {})...",
            if dry_run { "DRY RUN" } else { "LIVE UPLOAD" }
        ),
    );

    let (redis_enabled, redis_url, redis_password) = {
        let guard = state.read().await;
        (
            guard.settings.redis_enabled,
            guard.settings.redis_url.clone(),
            guard.settings.redis_password.clone(),
        )
    };

    let consumer_name = format!("worker-{}", std::process::id());
    let mut mq_opt: Option<RedisMq> = None;
    let mut pubsub_opt: Option<redis::aio::PubSub> = None;
    let mut need_redis_sync = true;

    if redis_enabled {
        match RedisMq::connect(&redis_url, &redis_password).await {
            Ok(mut mq) => {
                logger.success(
                    "RedisMQ",
                    format!(
                        "Đã kết nối RedisMQ tại {} — sử dụng Delayed ZSET + Stream + Pub/Sub (0% CPU khi chờ).",
                        mq.endpoint()
                    ),
                );
                if let Ok(reclaimed) = mq.reclaim_stale_jobs(&consumer_name, 60_000, 16).await {
                    if !reclaimed.is_empty() {
                        logger.info(
                            "RedisMQ",
                            format!(
                                "Đã thu hồi {} job tồn đọng từ consumer group '{}'.",
                                reclaimed.len(),
                                redis_mq::CONSUMER_GROUP
                            ),
                        );
                        for stale in reclaimed {
                            let _ = mq.ack_job(&stale.msg_id).await;
                        }
                    }
                }
                match mq.subscribe_wake().await {
                    Ok(ps) => {
                        pubsub_opt = Some(ps);
                    }
                    Err(err) => {
                        logger.warn(
                            "RedisMQ",
                            format!(
                                "Không thể đăng ký kênh Pub/Sub '{}' ({err}) — vẫn chạy với ngủ tĩnh chính xác.",
                                redis_mq::CHANNEL_WAKE
                            ),
                        );
                    }
                }
                mq_opt = Some(mq);
            }
            Err(err) => {
                logger.warn(
                    "RedisMQ",
                    format!(
                        "Không thể kết nối RedisMQ ({err}). Tự động chuyển sang chế độ ngủ tĩnh trong ứng dụng (in-app exact-sleep, 0% CPU)."
                    ),
                );
            }
        }
    } else {
        logger.info(
            "Engine",
            "RedisMQ đang tắt trong Cài đặt — sử dụng chế độ ngủ tĩnh chính xác trong ứng dụng (0% CPU khi chờ).",
        );
    }

    let mut published_in_run = 0usize;
    let mut failed_in_run_ids: HashSet<String> = HashSet::new();
    let mut last_wait_key: Option<(usize, String, String)> = None;

    loop {
        if cancel_flag.load(Ordering::SeqCst) {
            logger.warn("Engine", "Automation đã tạm dừng theo yêu cầu người dùng.");
            emit_progress(
                &tx,
                None,
                "Đã tạm dừng Automation",
                0.0,
                AutomationState::Paused,
            );
            return;
        }

        let plan_opt = {
            let mut guard = state.write().await;
            guard.reload_plans_from_storage();
            guard.plans.iter().find(|p| p.id == plan_id).cloned()
        };

        let Some(plan) = plan_opt else {
            let msg = format!("Không tìm thấy kế hoạch ID '{plan_id}'.");
            logger.error("Engine", &msg);
            emit_notification(&tx, true, msg);
            return;
        };

        // Exclude episodes that already failed during this run so we never spin in an
        // infinite retry loop burning AI API tokens on a broken episode.
        let mut plan_for_eval = plan.clone();
        if !failed_in_run_ids.is_empty() {
            plan_for_eval
                .episodes
                .retain(|e| !failed_in_run_ids.contains(&e.id));
        }

        // Keep Redis yt:schedule synchronized with SQLite whenever schedule changes or after a job runs.
        if let Some(mq) = mq_opt.as_mut() {
            if need_redis_sync {
                match mq.sync_plan_schedule(&plan_for_eval).await {
                    Ok(count) => {
                        logger.info(
                            "RedisMQ",
                            format!(
                                "Đã đồng bộ {count} tập chờ đăng vào hàng đợi '{}'.",
                                redis_mq::KEY_SCHEDULE_ZSET
                            ),
                        );
                        need_redis_sync = false;
                    }
                    Err(err) => {
                        logger.warn(
                            "RedisMQ",
                            format!("Lỗi đồng bộ RedisMQ ({err}). Chuyển sang ngủ tĩnh cục bộ."),
                        );
                        mq_opt = None;
                        pubsub_opt = None;
                    }
                }
            }
        }

        // If RedisMQ is connected, atomically promote due jobs and consume from `yt:ready`.
        let mut claimed_redis_job: Option<redis_mq::ReadyJob> = None;
        if let Some(mq) = mq_opt.as_mut() {
            let now_ts = Local::now().timestamp();
            match mq.promote_due_jobs(now_ts).await {
                Ok(_) => match mq.consume_ready_job(&consumer_name, 0).await {
                    Ok(job_opt) => {
                        claimed_redis_job = job_opt;
                    }
                    Err(err) => {
                        logger.warn(
                            "RedisMQ",
                            format!("Lỗi đọc job từ yt:ready ({err}). Chuyển sang ngủ tĩnh cục bộ."),
                        );
                        mq_opt = None;
                        pubsub_opt = None;
                    }
                },
                Err(err) => {
                    logger.warn(
                        "RedisMQ",
                        format!("Lỗi promote_due_jobs ({err}). Chuyển sang ngủ tĩnh cục bộ."),
                    );
                    mq_opt = None;
                    pubsub_opt = None;
                }
            }
        }

        let now = Local::now().naive_local();
        let decision = select_next_due_episode(&plan_for_eval, now);

        // If Redis delivered a ready job, re-verify strictly against SQLite decision & daily cap.
        if let Some(job) = claimed_redis_job {
            let job_matches_plan = job.plan_id == plan_id;
            let job_is_due_in_sqlite = matches!(&decision, DueEpisodeDecision::Due(due_ep_id) if *due_ep_id == job.episode_id)
                || (job_matches_plan
                    && matches!(&decision, DueEpisodeDecision::Due(_))
                    && plan_for_eval.episodes.iter().any(|e| {
                        e.id == job.episode_id
                            && matches!(
                                e.status,
                                EpisodeStatus::Planned
                                    | EpisodeStatus::VideoReady
                                    | EpisodeStatus::Failed
                            )
                            && parse_episode_scheduled_dt(e, now.date()) <= now
                    }));

            if !job_matches_plan || !job_is_due_in_sqlite {
                if let Some(mq) = mq_opt.as_mut() {
                    let _ = mq.ack_job(&job.msg_id).await;
                }
                need_redis_sync = true;
                continue;
            }

            last_wait_key = None;
            let ep_index = plan
                .episodes
                .iter()
                .find(|e| e.id == job.episode_id)
                .map(|e| e.index)
                .unwrap_or(0);

            logger.info(
                "Engine",
                format!(
                    "--- [RedisMQ] Đang xử lý Tập #{ep_index} (đến lịch {}, msg={}) ---",
                    now.format("%Y-%m-%d %H:%M"),
                    job.msg_id
                ),
            );

            match execute_episode_pipeline(
                &plan_id,
                &job.episode_id,
                dry_run,
                PipelineMode::FullOrUploadExisting,
                &state,
                &tx,
                &logger,
                &cancel_flag,
            )
            .await
            {
                Ok(EpisodeOutcome::Published(_)) => {
                    published_in_run += 1;
                    if let Some(mq) = mq_opt.as_mut() {
                        let _ = mq.ack_job(&job.msg_id).await;
                        let _ = mq
                            .remove_episode_from_schedule(&plan_id, &job.episode_id)
                            .await;
                    }
                    need_redis_sync = true;
                }
                Ok(EpisodeOutcome::VideoReady(_)) => {
                    if let Some(mq) = mq_opt.as_mut() {
                        let _ = mq.ack_job(&job.msg_id).await;
                    }
                    need_redis_sync = true;
                }
                Ok(EpisodeOutcome::Paused(idx, stage_label)) => {
                    if let Some(mq) = mq_opt.as_mut() {
                        let _ = mq.ack_job(&job.msg_id).await;
                    }
                    let session = PausedSession {
                        plan_id: plan_id.clone(),
                        episode_id: job.episode_id.clone(),
                        episode_index: idx,
                        kind: PausedSessionKind::Automation,
                        stage_label: stage_label.clone(),
                        dry_run,
                        paused_at: Local::now().format("%H:%M:%S %d/%m/%Y").to_string(),
                    };
                    persist_paused_session(&state, &tx, Some(session)).await;
                    logger.warn(
                        "Engine",
                        format!("Automation đã tạm dừng ở Tập #{idx} ({stage_label})."),
                    );
                    emit_progress(
                        &tx,
                        Some(idx),
                        format!("Đã tạm dừng ở Tập #{idx} ({stage_label})"),
                        0.0,
                        AutomationState::Paused,
                    );
                    return;
                }
                Err(err) => {
                    failed_in_run_ids.insert(job.episode_id.clone());
                    if let Some(mq) = mq_opt.as_mut() {
                        let _ = mq.ack_job(&job.msg_id).await;
                        let _ = mq
                            .push_dlq(&plan_id, &job.episode_id, &err.to_string())
                            .await;
                    }
                    need_redis_sync = true;
                    logger.error(
                        "Engine",
                        format!(
                            "Tập #{ep_index} gặp lỗi ({err}). Đã ghi vào DLQ '{}' và bỏ qua trong phiên này.",
                            redis_mq::KEY_DLQ_STREAM
                        ),
                    );
                }
            }
            continue;
        }

        match decision {
            DueEpisodeDecision::Due(ep_id) => {
                last_wait_key = None;
                let ep_index = plan
                    .episodes
                    .iter()
                    .find(|e| e.id == ep_id)
                    .map(|e| e.index)
                    .unwrap_or(0);

                logger.info(
                    "Engine",
                    format!(
                        "--- Đang xử lý Tập #{ep_index} (đến lịch {}) ---",
                        now.format("%Y-%m-%d %H:%M")
                    ),
                );

                match execute_episode_pipeline(
                    &plan_id,
                    &ep_id,
                    dry_run,
                    PipelineMode::FullOrUploadExisting,
                    &state,
                    &tx,
                    &logger,
                    &cancel_flag,
                )
                .await
                {
                    Ok(EpisodeOutcome::Published(_)) => {
                        published_in_run += 1;
                        if let Some(mq) = mq_opt.as_mut() {
                            let _ = mq.remove_episode_from_schedule(&plan_id, &ep_id).await;
                        }
                        need_redis_sync = true;
                    }
                    Ok(EpisodeOutcome::VideoReady(_)) => {
                        need_redis_sync = true;
                    }
                    Ok(EpisodeOutcome::Paused(idx, stage_label)) => {
                        let session = PausedSession {
                            plan_id: plan_id.clone(),
                            episode_id: ep_id.clone(),
                            episode_index: idx,
                            kind: PausedSessionKind::Automation,
                            stage_label: stage_label.clone(),
                            dry_run,
                            paused_at: Local::now().format("%H:%M:%S %d/%m/%Y").to_string(),
                        };
                        persist_paused_session(&state, &tx, Some(session)).await;
                        logger.warn(
                            "Engine",
                            format!("Automation đã tạm dừng ở Tập #{idx} ({stage_label})."),
                        );
                        emit_progress(
                            &tx,
                            Some(idx),
                            format!("Đã tạm dừng ở Tập #{idx} ({stage_label})"),
                            0.0,
                            AutomationState::Paused,
                        );
                        return;
                    }
                    Err(err) => {
                        failed_in_run_ids.insert(ep_id.clone());
                        if let Some(mq) = mq_opt.as_mut() {
                            let _ = mq.push_dlq(&plan_id, &ep_id, &err.to_string()).await;
                        }
                        need_redis_sync = true;
                        logger.error(
                            "Engine",
                            format!(
                                "Tập #{ep_index} gặp lỗi ({err}). Bỏ qua trong phiên này để tránh tiêu hao token..."
                            ),
                        );
                    }
                }
            }

            DueEpisodeDecision::WaitingForSchedule {
                next_episode_index,
                next_scheduled_at,
                reason,
            } => {
                let redis_next_ts = if let Some(mq) = mq_opt.as_mut() {
                    match mq.next_scheduled_timestamp_for_plan(&plan_id).await {
                        Ok(ts) => ts,
                        Err(err) => {
                            logger.warn(
                                "RedisMQ",
                                format!("Mất kết nối RedisMQ khi đọc lịch kế tiếp ({err}). Chuyển sang ngủ tĩnh cục bộ."),
                            );
                            mq_opt = None;
                            pubsub_opt = None;
                            None
                        }
                    }
                } else {
                    None
                };

                let sleep_dur = compute_exact_wait_duration(&plan_for_eval, now, redis_next_ts);
                let wait_key = (
                    next_episode_index,
                    next_scheduled_at.clone(),
                    reason.clone(),
                );
                if last_wait_key.as_ref() != Some(&wait_key) {
                    let mode_tag = if mq_opt.is_some() {
                        "RedisMQ"
                    } else {
                        "Ngủ tĩnh"
                    };
                    logger.info(
                        "Engine",
                        format!(
                            "[{mode_tag}] Chưa tới lịch đăng Tập #{next_episode_index} ({next_scheduled_at}). {reason}. Sẽ ngủ tĩnh {} (0% CPU) và thức dậy đúng giờ.",
                            format_wait_duration_vi(sleep_dur)
                        ),
                    );
                    emit_progress(
                        &tx,
                        Some(next_episode_index),
                        format!(
                            "Chờ lịch đăng Tập #{next_episode_index} ({next_scheduled_at}) — ngủ tĩnh 0% CPU"
                        ),
                        0.0,
                        AutomationState::Running,
                    );
                    last_wait_key = Some(wait_key);
                }

                // Re-check cancel_flag right before sleeping so a PauseAutomation arriving
                // between loop start and select! is never missed.
                if cancel_flag.load(Ordering::SeqCst) {
                    logger.warn("Engine", "Automation đã tạm dừng trong lúc chờ lịch đăng.");
                    emit_progress(
                        &tx,
                        Some(next_episode_index),
                        "Đã tạm dừng Automation",
                        0.0,
                        AutomationState::Paused,
                    );
                    return;
                }

                // Zero-CPU static sleep using tokio::select! — wakes immediately on:
                // 1) PauseAutomation (`cancel_notify`)
                // 2) UI schedule change (`schedule_notify`)
                // 3) Redis Pub/Sub `yt:wake` (when connected)
                // 4) Exact scheduled timestamp (`tokio::time::sleep(sleep_dur)`)
                let sleep_fut = tokio::time::sleep(sleep_dur);
                tokio::pin!(sleep_fut);

                if let Some(pubsub) = pubsub_opt.as_mut() {
                    let mut msg_stream = pubsub.on_message();
                    tokio::select! {
                        _ = cancel_notify.notified() => {
                            if cancel_flag.load(Ordering::SeqCst) {
                                logger.warn("Engine", "Automation đã tạm dừng trong lúc chờ lịch đăng.");
                                emit_progress(
                                    &tx,
                                    Some(next_episode_index),
                                    "Đã tạm dừng Automation",
                                    0.0,
                                    AutomationState::Paused,
                                );
                                return;
                            }
                        }
                        _ = schedule_notify.notified() => {
                            need_redis_sync = true;
                            last_wait_key = None;
                            logger.info("Engine", "Phát hiện thay đổi lịch đăng — đánh thức bộ lập lịch ngay lập tức.");
                        }
                        msg = msg_stream.next() => {
                            match msg {
                                Some(_) => {
                                    // Do NOT set need_redis_sync = true here: sync_plan_schedule
                                    // itself publishes "wake" to yt:wake, so re-syncing on every
                                    // Pub/Sub wake would cause an infinite self-wake spin loop.
                                    // Simply waking up re-evaluates promote_due_jobs, SQLite
                                    // schedule, and next_scheduled_timestamp_for_plan cleanly.
                                }
                                None => {
                                    drop(msg_stream);
                                    pubsub_opt = None;
                                    logger.warn("RedisMQ", "Kênh Pub/Sub yt:wake bị ngắt — tiếp tục với ngủ tĩnh cục bộ.");
                                }
                            }
                        }
                        _ = &mut sleep_fut => {}
                    }
                } else {
                    tokio::select! {
                        _ = cancel_notify.notified() => {
                            if cancel_flag.load(Ordering::SeqCst) {
                                logger.warn("Engine", "Automation đã tạm dừng trong lúc chờ lịch đăng.");
                                emit_progress(
                                    &tx,
                                    Some(next_episode_index),
                                    "Đã tạm dừng Automation",
                                    0.0,
                                    AutomationState::Paused,
                                );
                                return;
                            }
                        }
                        _ = schedule_notify.notified() => {
                            need_redis_sync = true;
                            last_wait_key = None;
                            logger.info("Engine", "Phát hiện thay đổi lịch đăng — đánh thức bộ lập lịch ngay lập tức.");
                        }
                        _ = &mut sleep_fut => {}
                    }
                }
            }

            DueEpisodeDecision::AllCompleted => {
                let failed_in_run = failed_in_run_ids.len();
                let summary = if published_in_run == 0 && failed_in_run == 0 {
                    "Tất cả các tập trong series này đã được xuất bản!".to_string()
                } else {
                    format!(
                        "Hoàn tất phiên Automation: {published_in_run} tập thành công, {failed_in_run} tập lỗi."
                    )
                };
                logger.success("Engine", &summary);
                emit_progress(&tx, None, &summary, 1.0, AutomationState::Completed);
                emit_notification(&tx, failed_in_run > 0 && published_in_run == 0, summary);
                return;
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PipelineMode {
    /// Runs stages 1–3 only (Script -> Audio -> Video), marks episode `VideoReady`, and does NOT upload.
    /// When `force_regenerate` is false, any format (16:9 or 9:16) that already exists on disk
    /// is preserved and only missing requested format(s) are rendered.
    GenerateVideoOnly { force_regenerate: bool },
    /// Reuses existing valid video file(s) on disk if all requested formats are present (jumping straight to Stage 4 Upload);
    /// otherwise renders missing format(s) first, then uploads.
    FullOrUploadExisting,
}

enum EpisodeOutcome {
    Published(usize),
    VideoReady(usize),
    Paused(usize, String),
}

async fn persist_paused_session(
    state: &Arc<RwLock<SharedState>>,
    tx: &UnboundedSender<EngineEvent>,
    session: Option<PausedSession>,
) {
    {
        let guard = state.read().await;
        let _ = guard.storage.save_paused_session(session.as_ref());
    }
    let _ = tx.send(EngineEvent::PausedSessionUpdated(session));
}

/// Runs the episode pipeline in either `GenerateVideoOnly` (stages 1–3) or
/// `FullOrUploadExisting` (skip stages 1–3 if a valid video file already exists, then Stage 4).
async fn execute_episode_pipeline(
    plan_id: &str,
    episode_id: &str,
    dry_run: bool,
    mode: PipelineMode,
    state: &Arc<RwLock<SharedState>>,
    tx: &UnboundedSender<EngineEvent>,
    logger: &AppLogger,
    cancel_flag: &Arc<AtomicBool>,
) -> Result<EpisodeOutcome> {
    let (settings, plan_snapshot, ep_snapshot, active_skills) = {
        let mut guard = state.write().await;
        guard.reload_plans_from_storage();
        let plan = guard
            .plans
            .iter()
            .find(|p| p.id == plan_id)
            .cloned()
            .ok_or_else(|| anyhow!("Không tìm thấy SeriesPlan '{plan_id}'"))?;
        let ep = plan
            .episodes
            .iter()
            .find(|e| e.id == episode_id)
            .cloned()
            .ok_or_else(|| anyhow!("Không tìm thấy Episode '{episode_id}'"))?;
        let active_skills = guard.load_enabled_skills_from_storage();
        (guard.settings.clone(), plan, ep, active_skills)
    };

    let ep_index = ep_snapshot.index;

    // Helper closure to check pause and revert episode status if paused mid-run.
    let check_pause = || cancel_flag.load(Ordering::SeqCst);

    let (video_path, updated_ep_for_upload) = if mode == PipelineMode::FullOrUploadExisting
        && ep_snapshot.has_required_videos()
    {
        let existing_path = if ep_snapshot.has_existing_video() {
            ep_snapshot.video_path.as_deref()
        } else {
            ep_snapshot.vertical_video_path.as_deref()
        }
        .unwrap_or("")
        .trim()
        .to_string();
        logger.info(
            "Pipeline",
            format!(
                "Tập #{ep_index}: Đã có đủ video cho định dạng {} tại '{existing_path}' — bỏ qua bước gọi AI & render, tiến hành đăng thẳng video!",
                ep_snapshot.video_format.short_label()
            ),
        );
        (PathBuf::from(existing_path), ep_snapshot.clone())
    } else {
        // =========================================================================
        // STAGE 1: Generating Script (or reusing existing AI-generated content)
        // =========================================================================
        let script = if ep_snapshot.has_generated_content() {
            logger.info(
                "Pipeline",
                format!(
                    "Tập #{ep_index:02} đã có nội dung AI sẵn — bỏ qua bước gọi AI, dùng trực tiếp kịch bản hiện có để tạo audio/video."
                ),
            );
            let existing_script = gemini::build_script_from_existing_episode(&ep_snapshot);
            match video::write_episode_metadata_json(
                &settings,
                plan_id,
                &ep_snapshot,
                &existing_script,
                None,
                None,
                None,
                None,
            ) {
                Ok(meta_path) => {
                    logger.info(
                        "Pipeline",
                        format!(
                            "Tập #{ep_index:02}: Đã ghi metadata JSON từ nội dung hiện có tại '{}'.",
                            meta_path.display()
                        ),
                    );
                }
                Err(err) => {
                    logger.warn(
                        "Pipeline",
                        format!("Tập #{ep_index:02}: Không thể ghi metadata JSON từ nội dung hiện có: {err}"),
                    );
                }
            }
            existing_script
        } else {
            update_and_persist_episode(state, tx, plan_id, episode_id, |ep| {
                ep.status = EpisodeStatus::GeneratingScript;
                ep.error_message = None;
            })
            .await?;

            emit_progress(
                tx,
                Some(ep_index),
                format!("Tập #{ep_index}: Đang tạo kịch bản & slide..."),
                0.15,
                AutomationState::Running,
            );

            let generated = if dry_run && !settings.has_gemini_configured() {
                logger.warn(
                    "Pipeline",
                    format!(
                        "[DRY RUN] Chưa cấu hình Gemini AI (API Key / CLI) — dùng kịch bản mẫu cho Tập #{ep_index}."
                    ),
                );
                gemini::build_sample_episode_script(&plan_snapshot, &ep_snapshot)
            } else {
                match gemini::generate_episode_script(
                    &settings,
                    &plan_snapshot,
                    &ep_snapshot,
                    &active_skills,
                    logger,
                )
                .await
                {
                    Ok(s) => s,
                    Err(err) => {
                        mark_episode_failed(state, tx, plan_id, episode_id, &err.to_string()).await;
                        return Err(err);
                    }
                }
            };

            update_and_persist_episode(state, tx, plan_id, episode_id, |ep| {
                ep.title = generated.title.clone();
                ep.description = generated.description.clone();
                ep.tags = generated.tags.clone();
                ep.narration_script = generated.narration_script.clone();
                ep.slides = generated.slides.clone();
            })
            .await?;

            let ep_after_script = {
                let guard = state.read().await;
                guard
                    .plans
                    .iter()
                    .find(|p| p.id == plan_id)
                    .and_then(|p| p.episodes.iter().find(|e| e.id == episode_id))
                    .cloned()
                    .unwrap_or_else(|| ep_snapshot.clone())
            };

            match video::write_episode_metadata_json(
                &settings,
                plan_id,
                &ep_after_script,
                &generated,
                None,
                None,
                None,
                None,
            ) {
                Ok(meta_path) => {
                    logger.info(
                        "Pipeline",
                        format!(
                            "Tập #{ep_index}: Đã lưu metadata JSON (Bước 1) tại '{}'.",
                            meta_path.display()
                        ),
                    );
                }
                Err(err) => {
                    logger.warn(
                        "Pipeline",
                        format!("Tập #{ep_index}: Không thể ghi metadata JSON sau Bước 1: {err}"),
                    );
                }
            }

            generated
        };

        if check_pause() {
            revert_paused_episode(state, tx, plan_id, episode_id).await;
            return Ok(EpisodeOutcome::Paused(
                ep_index,
                "Sau bước tạo kịch bản".to_string(),
            ));
        }

        // =========================================================================
        // STAGE 2: Generating Audio (TTS)
        // =========================================================================
        update_and_persist_episode(state, tx, plan_id, episode_id, |ep| {
            ep.status = EpisodeStatus::GeneratingAudio;
            ep.error_message = None;
        })
        .await?;

        emit_progress(
            tx,
            Some(ep_index),
            format!("Tập #{ep_index}: Đang tổng hợp giọng đọc từng slide qua CIT Voice Studio..."),
            0.40,
            AutomationState::Running,
        );

        let work_dir = video::episode_work_dir(&settings, plan_id, ep_index);
        let wav_path = work_dir.join("narration.wav");
        let tts_cache_dir = video::episode_tts_cache_dir(&settings, plan_id, ep_index);

        let tx_status = tx.clone();
        if let Err(err) =
            cit_sidecar::ensure_running(&settings.cit_voice_url, logger, move |status| {
                let _ = tx_status.send(EngineEvent::CitSidecarStatusChanged(status));
            })
            .await
        {
            mark_episode_failed(state, tx, plan_id, episode_id, &err.to_string()).await;
            return Err(err);
        }

        let tts_result = match video::generate_tts_audio_with_cache(
            &settings,
            &script.narration_script,
            &script.slides,
            &work_dir,
            &wav_path,
            Some(&tts_cache_dir),
            Some(cancel_flag),
            logger,
        )
        .await
        {
            Ok(video::TtsSynthesisOutcome::Completed(res)) => res,
            Ok(video::TtsSynthesisOutcome::Paused {
                completed_slides,
                total_slides,
            }) => {
                revert_paused_episode(state, tx, plan_id, episode_id).await;
                return Ok(EpisodeOutcome::Paused(
                    ep_index,
                    format!("Tạo giọng đọc ({completed_slides}/{total_slides} slide — đã cache)"),
                ));
            }
            Err(err) => {
                mark_episode_failed(state, tx, plan_id, episode_id, &err.to_string()).await;
                return Err(err);
            }
        };

        if check_pause() {
            revert_paused_episode(state, tx, plan_id, episode_id).await;
            return Ok(EpisodeOutcome::Paused(
                ep_index,
                "Sau bước tạo giọng đọc (đã cache 100%)".to_string(),
            ));
        }

        // =========================================================================
        // STAGE 3: Rendering Video (Remotion 16:9 / FFmpeg fallback with exact timings)
        // =========================================================================
        update_and_persist_episode(state, tx, plan_id, episode_id, |ep| {
            ep.status = EpisodeStatus::RenderingVideo;
        })
        .await?;

        emit_progress(
            tx,
            Some(ep_index),
            format!("Tập #{ep_index}: Đang render video 16:9 đồng bộ audio..."),
            0.65,
            AutomationState::Running,
        );

        let updated_ep_for_render = {
            let guard = state.read().await;
            guard
                .plans
                .iter()
                .find(|p| p.id == plan_id)
                .and_then(|p| p.episodes.iter().find(|e| e.id == episode_id))
                .cloned()
                .unwrap_or_else(|| ep_snapshot.clone())
        };

        let metadata_json_path = match video::write_episode_metadata_json(
            &settings,
            plan_id,
            &updated_ep_for_render,
            &script,
            Some(&tts_result.wav_path),
            Some(tts_result.total_duration_secs),
            Some(&tts_result.slide_timings),
            Some(&tts_result.subtitles),
        ) {
            Ok(meta_path) => {
                logger.info(
                    "Pipeline",
                    format!(
                        "Tập #{ep_index}: Đã cập nhật metadata JSON (audio {:.1}s, {} slide timings, {} phụ đề) tại '{}'.",
                        tts_result.total_duration_secs,
                        tts_result.slide_timings.len(),
                        tts_result.subtitles.len(),
                        meta_path.display()
                    ),
                );
                Some(meta_path)
            }
            Err(err) => {
                logger.warn(
                    "Pipeline",
                    format!("Tập #{ep_index}: Không thể cập nhật metadata JSON sau TTS: {err}"),
                );
                None
            }
        };

        if !tts_result.subtitles.is_empty() {
            match video::write_episode_srt(&settings, plan_id, ep_index, &tts_result.subtitles) {
                Ok(srt_path) => {
                    logger.info(
                        "Pipeline",
                        format!(
                            "Tập #{ep_index}: Đã xuất file phụ đề SRT ({} cues) tại '{}'.",
                            tts_result.subtitles.len(),
                            srt_path.display()
                        ),
                    );
                }
                Err(err) => {
                    logger.warn(
                        "Pipeline",
                        format!("Tập #{ep_index}: Không thể xuất file phụ đề SRT: {err}"),
                    );
                }
            }
        }

        let force_regenerate = matches!(
            mode,
            PipelineMode::GenerateVideoOnly {
                force_regenerate: true
            }
        );
        let want_16x9 = updated_ep_for_render.video_format.includes_16x9();
        let want_9x16 = updated_ep_for_render.video_format.includes_9x16();

        let existing_16x9 = if updated_ep_for_render.has_existing_video() {
            updated_ep_for_render
                .video_path
                .as_deref()
                .map(|s| PathBuf::from(s.trim()))
        } else {
            None
        };
        let existing_9x16 = if updated_ep_for_render.has_existing_vertical_video() {
            updated_ep_for_render
                .vertical_video_path
                .as_deref()
                .map(|s| PathBuf::from(s.trim()))
        } else {
            None
        };

        let need_render_16x9 = want_16x9 && (force_regenerate || existing_16x9.is_none());
        let need_render_9x16 = want_9x16 && (force_regenerate || existing_9x16.is_none());

        let rendered_16x9_path = if need_render_16x9 {
            match video::render_video_from_audio(
                &settings,
                plan_id,
                &updated_ep_for_render,
                &script,
                &work_dir,
                &tts_result.wav_path,
                tts_result.total_duration_secs,
                Some(&tts_result.slide_timings),
                Some(&tts_result.subtitles),
                metadata_json_path.as_deref(),
                logger,
            )
            .await
            {
                Ok(path) => Some(path),
                Err(err) => {
                    mark_episode_failed(state, tx, plan_id, episode_id, &err.to_string()).await;
                    return Err(err);
                }
            }
        } else {
            if want_16x9 && existing_16x9.is_some() {
                logger.info(
                    "Video/Render",
                    format!(
                        "Tập #{ep_index}: Giữ nguyên video 16:9 đã tồn tại (không ghi đè)."
                    ),
                );
            }
            None
        };

        let rendered_9x16_path = if need_render_9x16 {
            emit_progress(
                tx,
                Some(ep_index),
                format!("Tập #{ep_index}: Đang render video dọc 9:16 (TikTok / Shorts)..."),
                0.76,
                AutomationState::Running,
            );
            match video::render_vertical_video_from_audio(
                &settings,
                plan_id,
                &updated_ep_for_render,
                &script,
                &work_dir,
                &tts_result.wav_path,
                tts_result.total_duration_secs,
                Some(&tts_result.slide_timings),
                Some(&tts_result.subtitles),
                metadata_json_path.as_deref(),
                &active_skills,
                logger,
            )
            .await
            {
                Ok(path) => Some(path),
                Err(err) => {
                    mark_episode_failed(state, tx, plan_id, episode_id, &err.to_string()).await;
                    return Err(err);
                }
            }
        } else {
            if want_9x16 && existing_9x16.is_some() {
                logger.info(
                    "Video/Render",
                    format!(
                        "Tập #{ep_index}: Giữ nguyên video 9:16 đã tồn tại (không ghi đè)."
                    ),
                );
            }
            None
        };

        let effective_16x9 = rendered_16x9_path.clone().or(existing_16x9);
        let effective_9x16 = rendered_9x16_path.clone().or(existing_9x16);

        let primary_rendered_path = rendered_16x9_path
            .clone()
            .or_else(|| rendered_9x16_path.clone())
            .or_else(|| effective_16x9.clone())
            .or_else(|| effective_9x16.clone())
            .ok_or_else(|| anyhow!("Không có định dạng video nào được render cho Tập #{ep_index}"))?;

        let primary_upload_path = effective_16x9
            .clone()
            .or_else(|| effective_9x16.clone())
            .unwrap_or_else(|| primary_rendered_path.clone());

        // Best-effort auto-generation of 1280x720 YouTube Thumbnail (Remotion still -> FFmpeg fallback)
        let generated_thumbnail_path = match video::generate_episode_thumbnail(
            &settings,
            plan_id,
            &updated_ep_for_render,
            &script.slides,
            &work_dir,
            logger,
        )
        .await
        {
            Ok(thumb_path) => {
                logger.success(
                    "Video/Thumbnail",
                    format!(
                        "Đã tạo thumbnail 1280x720 cho Tập #{ep_index} tại '{}'.",
                        thumb_path.display()
                    ),
                );
                Some(thumb_path.to_string_lossy().to_string())
            }
            Err(err) => {
                logger.warn(
                    "Video/Thumbnail",
                    format!(
                        "Không thể tạo thumbnail cho Tập #{ep_index} ({err}). Video MP4 vẫn hợp lệ."
                    ),
                );
                None
            }
        };

        // Only clean up temp working files AFTER the final MP4(s) are verified to exist and be non-empty
        // and thumbnail generation has completed.
        video::cleanup_work_dir_after_mp4(&work_dir, &primary_rendered_path, logger);

        if matches!(mode, PipelineMode::GenerateVideoOnly { .. }) {
            update_and_persist_episode(state, tx, plan_id, episode_id, |ep| {
                if let Some(ref p16) = rendered_16x9_path {
                    ep.video_path = Some(p16.to_string_lossy().to_string());
                }
                if let Some(ref p9) = rendered_9x16_path {
                    ep.vertical_video_path = Some(p9.to_string_lossy().to_string());
                }
                if let Some(ref tp) = generated_thumbnail_path {
                    ep.thumbnail_path = Some(tp.clone());
                }
                ep.status = EpisodeStatus::VideoReady;
                ep.error_message = None;
            })
            .await?;

            logger.success(
                "Video/Render",
                format!(
                    "Đã tạo xong video Tập #{ep_index} ({}) tại '{}' (trạng thái: Đã tạo video — chưa tải lên YouTube).",
                    updated_ep_for_render.video_format.short_label(),
                    primary_rendered_path.display()
                ),
            );

            return Ok(EpisodeOutcome::VideoReady(ep_index));
        }

        update_and_persist_episode(state, tx, plan_id, episode_id, |ep| {
            if let Some(ref p16) = rendered_16x9_path {
                ep.video_path = Some(p16.to_string_lossy().to_string());
            }
            if let Some(ref p9) = rendered_9x16_path {
                ep.vertical_video_path = Some(p9.to_string_lossy().to_string());
            }
            if let Some(ref tp) = generated_thumbnail_path {
                ep.thumbnail_path = Some(tp.clone());
            }
        })
        .await?;

        if check_pause() {
            revert_paused_episode(state, tx, plan_id, episode_id).await;
            return Ok(EpisodeOutcome::Paused(
                ep_index,
                "Sau bước render video — chuẩn bị đăng tải".to_string(),
            ));
        }

        let mut ep_for_upload = updated_ep_for_render;
        if let Some(ref p16) = rendered_16x9_path {
            ep_for_upload.video_path = Some(p16.to_string_lossy().to_string());
        }
        if let Some(ref p9) = rendered_9x16_path {
            ep_for_upload.vertical_video_path = Some(p9.to_string_lossy().to_string());
        }
        if let Some(tp) = generated_thumbnail_path {
            ep_for_upload.thumbnail_path = Some(tp);
        }

        (primary_upload_path, ep_for_upload)
    };

    // =========================================================================
    // STAGE 4: Uploading to YouTube (or Dry Run simulation)
    // =========================================================================
    update_and_persist_episode(state, tx, plan_id, episode_id, |ep| {
        ep.status = EpisodeStatus::Uploading;
        ep.error_message = None;
    })
    .await?;

    emit_progress(
        tx,
        Some(ep_index),
        format!(
            "Tập #{ep_index}: {}...",
            if dry_run {
                "[DRY RUN] Mô phỏng upload YouTube"
            } else {
                "Đang upload video lên YouTube"
            }
        ),
        0.88,
        AutomationState::Running,
    );

    let (video_id, youtube_url) = if dry_run {
        let fake_id = format!("dryrun-ep{:02}", ep_index);
        let fake_url = format!("https://youtu.be/{fake_id}");
        logger.success(
            "YouTube/Upload",
            format!(
                "[DRY RUN] Bỏ qua upload thật cho Tập #{ep_index}. File MP4 đã tạo tại '{}'. Link mô phỏng: {fake_url}",
                video_path.display()
            ),
        );
        (fake_id, fake_url)
    } else {
        let latest_settings = state.read().await.settings.clone();
        match youtube::upload_video(
            &latest_settings,
            &updated_ep_for_upload,
            &video_path,
            logger,
        )
        .await
        {
            Ok((vid_id, yt_url)) => {
                // Best-effort custom thumbnail upload (never fails an already-uploaded video)
                if updated_ep_for_upload.has_existing_thumbnail() {
                    if let Some(thumb_path) = updated_ep_for_upload.thumbnail_path.as_deref() {
                        if let Err(err) = youtube::upload_thumbnail(
                            &latest_settings,
                            &vid_id,
                            std::path::Path::new(thumb_path),
                            logger,
                        )
                        .await
                        {
                            logger.warn(
                                "YouTube/Thumbnail",
                                format!(
                                    "Không thể gắn custom thumbnail cho video '{vid_id}' ({err}). Kênh có thể chưa xác minh tính năng Custom Thumbnails — video vẫn đã đăng thành công."
                                ),
                            );
                        }
                    }
                }
                (vid_id, yt_url)
            }
            Err(err) => {
                mark_episode_failed(state, tx, plan_id, episode_id, &err.to_string()).await;
                return Err(err);
            }
        }
    };

    let published_ts = Local::now().to_rfc3339();
    update_and_persist_episode(state, tx, plan_id, episode_id, |ep| {
        ep.status = EpisodeStatus::Published;
        ep.youtube_video_id = Some(video_id.clone());
        ep.youtube_url = Some(youtube_url.clone());
        ep.published_at = Some(published_ts.clone());
        ep.error_message = None;
    })
    .await?;

    if !dry_run {
        video::clear_episode_tts_cache(&settings, plan_id, ep_index);
    }

    // Best-effort automatic YouTube Playlist insertion (configured per SeriesPlan).
    if let Some(playlist_id) = plan_snapshot
        .youtube_playlist_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if dry_run {
            logger.info(
                "YouTube/Playlist",
                format!(
                    "[DRY RUN] Bỏ qua thêm video '{video_id}' vào YouTube Playlist '{playlist_id}'."
                ),
            );
        } else {
            let latest_settings = state.read().await.settings.clone();
            match youtube::add_video_to_playlist(&latest_settings, playlist_id, &video_id, logger)
                .await
            {
                Ok(refreshed) => {
                    if let Some(new_at) = refreshed {
                        let updated = {
                            let mut guard = state.write().await;
                            guard.settings.youtube_access_token = new_at;
                            let snap = guard.settings.clone();
                            let _ = guard.storage.save_settings(&snap);
                            snap
                        };
                        let _ = tx.send(EngineEvent::SettingsUpdated(updated));
                    }
                }
                Err(err) => {
                    logger.warn(
                        "YouTube/Playlist",
                        format!(
                            "Video Tập #{ep_index} đã đăng YouTube thành công nhưng thêm vào Playlist '{playlist_id}' thất bại: {err}"
                        ),
                    );
                }
            }
        }
    }

    // Best-effort parallel TikTok upload (Inbox Draft so automated runs stay 100% compliant
    // with TikTok Direct Post UX Guidelines; never fails an already-published YouTube episode).
    if !dry_run {
        let latest_settings = state.read().await.settings.clone();
        if latest_settings.tiktok_auto_publish && latest_settings.has_tiktok_oauth() {
            if let Some(tt_video_path) = updated_ep_for_upload.best_tiktok_video_path() {
                let tt_req = TikTokPublishRequest {
                    plan_id: plan_id.to_string(),
                    episode_id: episode_id.to_string(),
                    video_path: tt_video_path.to_string(),
                    caption: updated_ep_for_upload.title.clone(),
                    privacy_level: None,
                    allow_comment: false,
                    allow_duet: false,
                    allow_stitch: false,
                    mode: TikTokPublishMode::InboxDraft,
                    music_usage_confirmed: true,
                };
                match tiktok::publish_video(&latest_settings, &tt_req, logger).await {
                    Ok((res, refreshed)) => {
                        if let Some((new_at, new_rt)) = refreshed {
                            let mut guard = state.write().await;
                            guard.settings.tiktok_access_token = new_at;
                            guard.settings.tiktok_refresh_token = new_rt;
                            let snapshot = guard.settings.clone();
                            let _ = guard.storage.save_settings(&snapshot);
                        }
                        let tt_ts = Local::now().to_rfc3339();
                        let pub_id = res.publish_id;
                        let _ = update_and_persist_episode(state, tx, plan_id, episode_id, |ep| {
                            ep.tiktok_publish_id = Some(pub_id);
                            ep.tiktok_published_at = Some(tt_ts);
                        })
                        .await;
                    }
                    Err(err) => {
                        logger.warn(
                            "TikTok/AutoPublish",
                            format!(
                                "Gửi bản nháp TikTok song song cho Tập #{ep_index} thất bại ({err}). Video YouTube vẫn đã đăng thành công."
                            ),
                        );
                    }
                }
            }
        }
    }

    emit_progress(
        tx,
        Some(ep_index),
        format!("Tập #{ep_index}: Đã xuất bản thành công!"),
        1.0,
        AutomationState::Running,
    );

    Ok(EpisodeOutcome::Published(ep_index))
}

async fn update_and_persist_episode<F>(
    state: &Arc<RwLock<SharedState>>,
    tx: &UnboundedSender<EngineEvent>,
    plan_id: &str,
    episode_id: &str,
    mutate: F,
) -> Result<()>
where
    F: FnOnce(&mut Episode),
{
    let updated_plan = {
        let mut guard = state.write().await;
        let plan = guard
            .plans
            .iter_mut()
            .find(|p| p.id == plan_id)
            .ok_or_else(|| anyhow!("SeriesPlan '{plan_id}' not found"))?;
        let ep = plan
            .episodes
            .iter_mut()
            .find(|e| e.id == episode_id)
            .ok_or_else(|| anyhow!("Episode '{episode_id}' not found"))?;
        mutate(ep);
        let cloned = plan.clone();
        let _ = guard.storage.upsert_plan(&cloned);
        cloned
    };

    let _ = tx.send(EngineEvent::PlanUpdated(updated_plan));
    Ok(())
}

async fn mark_episode_failed(
    state: &Arc<RwLock<SharedState>>,
    tx: &UnboundedSender<EngineEvent>,
    plan_id: &str,
    episode_id: &str,
    err_msg: &str,
) {
    let _ = update_and_persist_episode(state, tx, plan_id, episode_id, |ep| {
        ep.status = EpisodeStatus::Failed;
        ep.error_message = Some(err_msg.to_string());
    })
    .await;
}

async fn revert_paused_episode(
    state: &Arc<RwLock<SharedState>>,
    tx: &UnboundedSender<EngineEvent>,
    plan_id: &str,
    episode_id: &str,
) {
    let _ = update_and_persist_episode(state, tx, plan_id, episode_id, |ep| {
        if ep.status != EpisodeStatus::Published {
            ep.status = if ep.has_existing_video() {
                EpisodeStatus::VideoReady
            } else {
                EpisodeStatus::Planned
            };
        }
    })
    .await;
}

fn emit_progress(
    tx: &UnboundedSender<EngineEvent>,
    current_episode_index: Option<usize>,
    current_step: impl Into<String>,
    step_progress: f32,
    state: AutomationState,
) {
    let _ = tx.send(EngineEvent::ProgressUpdated(PipelineProgress {
        current_episode_index,
        current_step: current_step.into(),
        step_progress: step_progress.clamp(0.0, 1.0),
        state,
    }));
}

fn emit_notification(tx: &UnboundedSender<EngineEvent>, is_error: bool, message: String) {
    let _ = tx.send(EngineEvent::Notification { is_error, message });
}

async fn handle_import_skill_from_url(
    url: String,
    state: Arc<RwLock<SharedState>>,
    tx: UnboundedSender<EngineEvent>,
    logger: AppLogger,
) {
    let trimmed = url.trim().to_string();
    if trimmed.is_empty() {
        let msg = "Vui lòng nhập đường dẫn GitHub hoặc URL file Markdown.".to_string();
        logger.warn("Skills", &msg);
        emit_notification(&tx, true, msg);
        return;
    }

    if !trimmed.starts_with("http://") && !trimmed.starts_with("https://") {
        let msg = "URL Skill phải bắt đầu bằng http:// hoặc https://".to_string();
        logger.warn("Skills", &msg);
        emit_notification(&tx, true, msg);
        return;
    }

    let raw_url = storage::normalize_github_raw_url(&trimmed);
    logger.step("Skills", format!("Đang tải AI Skill từ '{raw_url}'..."));

    let client = match reqwest::Client::builder()
        .user_agent("AutoYouTubeStudio/0.1")
        .timeout(std::time::Duration::from_secs(30))
        .build()
    {
        Ok(c) => c,
        Err(err) => {
            let msg = format!("Không thể khởi tạo HTTP client: {err}");
            logger.error("Skills", &msg);
            emit_notification(&tx, true, msg);
            return;
        }
    };

    let resp = match client.get(&raw_url).send().await {
        Ok(r) => r,
        Err(err) => {
            let msg = format!("Không thể tải AI Skill từ URL: {err}");
            logger.error("Skills", &msg);
            emit_notification(&tx, true, msg);
            return;
        }
    };

    let status = resp.status();
    if !status.is_success() {
        let msg = format!("Tải AI Skill thất bại (HTTP {status}) từ '{raw_url}'.");
        logger.error("Skills", &msg);
        emit_notification(&tx, true, msg);
        return;
    }

    let body = match resp.text().await {
        Ok(t) => t,
        Err(err) => {
            let msg = format!("Không thể đọc nội dung AI Skill: {err}");
            logger.error("Skills", &msg);
            emit_notification(&tx, true, msg);
            return;
        }
    };

    if body.trim().is_empty() {
        let msg = "File AI Skill tải về đang trống.".to_string();
        logger.warn("Skills", &msg);
        emit_notification(&tx, true, msg);
        return;
    }

    let mut skill = storage::parse_skill_markdown(&body, Some(trimmed.clone()));
    let skill_name = skill.name.clone();

    let storage_handle = state.read().await.storage.clone();
    // Reuse existing ID if the same source URL was imported before so re-import updates cleanly.
    let existing_skills = storage_handle.load_skills();
    if let Some(existing) = existing_skills.iter().find(|s| {
        s.source_url
            .as_deref()
            .map(storage::normalize_github_raw_url)
            == Some(raw_url.clone())
    }) {
        skill.id = existing.id.clone();
        skill.scope = existing.scope;
    }

    match storage_handle.upsert_skill(skill) {
        Ok(updated_skills) => {
            let msg = format!(
                "Đã tải và lưu AI Skill '{skill_name}' thành công (tổng {} skills).",
                updated_skills.len()
            );
            logger.success("Skills", &msg);
            let _ = tx.send(EngineEvent::SkillsUpdated(updated_skills));
            emit_notification(&tx, false, msg);
        }
        Err(err) => {
            let msg = format!("Lỗi lưu AI Skill vào ổ đĩa: {err}");
            logger.error("Skills", &msg);
            emit_notification(&tx, true, msg);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::DashboardStats;
    use uuid::Uuid;

    #[tokio::test]
    async fn episode_state_transitions_persist_and_update_stats() {
        let temp_dir = std::env::temp_dir().join(format!("auto_yt_engine_test_{}", Uuid::new_v4()));
        let storage = Storage::new(&temp_dir);

        let ep1 = Episode {
            id: "ep-1".to_string(),
            index: 1,
            title: "Episode 1".to_string(),
            scheduled_date: "2026-12-06".to_string(),
            status: EpisodeStatus::Planned,
            ..Episode::default()
        };
        let ep2 = Episode {
            id: "ep-2".to_string(),
            index: 2,
            title: "Episode 2".to_string(),
            scheduled_date: "2026-12-07".to_string(),
            status: EpisodeStatus::Planned,
            ..Episode::default()
        };

        let plan = SeriesPlan {
            id: "plan-1".to_string(),
            name: "Test Series".to_string(),
            episodes: vec![ep1, ep2],
            ..SeriesPlan::default()
        };
        storage.upsert_plan(&plan).unwrap();

        let state = Arc::new(RwLock::new(SharedState {
            settings: AppSettings::default(),
            plans: vec![plan],
            storage: storage.clone(),
        }));
        let (tx, mut rx) = mpsc::unbounded_channel();

        // Transition ep-1 through stages to Published
        update_and_persist_episode(&state, &tx, "plan-1", "ep-1", |ep| {
            ep.status = EpisodeStatus::GeneratingScript;
        })
        .await
        .unwrap();

        update_and_persist_episode(&state, &tx, "plan-1", "ep-1", |ep| {
            ep.status = EpisodeStatus::Published;
            ep.published_at = Some("2026-12-06T12:00:00+07:00".to_string());
            ep.youtube_url = Some("https://youtu.be/dryrun-ep01".to_string());
        })
        .await
        .unwrap();

        // Mark ep-2 Failed
        mark_episode_failed(&state, &tx, "plan-1", "ep-2", "Simulated error").await;

        // Verify persisted plans & DashboardStats
        let reloaded = storage.load_plans().unwrap();
        assert_eq!(reloaded.len(), 1);
        let stats = DashboardStats::from_plans(&reloaded);
        assert_eq!(stats.total_episodes, 2);
        assert_eq!(stats.published_count, 1);
        assert_eq!(stats.failed_count, 1);
        assert!((stats.completion_pct - 50.0).abs() < 0.01);
        assert_eq!(stats.daily_uploads, vec![("2026-12-06".to_string(), 1)]);

        // Verify 3 PlanUpdated events were emitted
        let mut count = 0;
        while rx.try_recv().is_ok() {
            count += 1;
        }
        assert_eq!(count, 3);

        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[tokio::test]
    async fn reload_plans_from_storage_preserves_ui_edits() {
        let temp_dir = std::env::temp_dir().join(format!("auto_yt_sync_test_{}", Uuid::new_v4()));
        let storage = Storage::new(&temp_dir);

        let ep1 = Episode {
            id: "ep-1".to_string(),
            index: 1,
            title: "Original Title".to_string(),
            content_outline: "Original Outline".to_string(),
            ..Episode::default()
        };
        let mut plan = SeriesPlan {
            id: "plan-1".to_string(),
            name: "Sync Series".to_string(),
            episodes: vec![ep1],
            ..SeriesPlan::default()
        };
        storage.upsert_plan(&plan).unwrap();

        let state = Arc::new(RwLock::new(SharedState {
            settings: AppSettings::default(),
            plans: vec![plan.clone()],
            storage: storage.clone(),
        }));

        // Simulate UI editing the episode directly in Storage
        plan.episodes[0].title = "Edited By User".to_string();
        plan.episodes[0].content_outline = "User Custom Outline".to_string();
        storage.upsert_plan(&plan).unwrap();

        // Reload in engine before snapshotting / mutating
        {
            let mut guard = state.write().await;
            guard.reload_plans_from_storage();
            assert_eq!(guard.plans[0].episodes[0].title, "Edited By User");
            assert_eq!(
                guard.plans[0].episodes[0].content_outline,
                "User Custom Outline"
            );
        }

        let (tx, _rx) = mpsc::unbounded_channel();
        update_and_persist_episode(&state, &tx, "plan-1", "ep-1", |ep| {
            ep.status = EpisodeStatus::GeneratingScript;
        })
        .await
        .unwrap();

        let reloaded = storage.load_plans().unwrap();
        assert_eq!(reloaded[0].episodes[0].title, "Edited By User");
        assert_eq!(
            reloaded[0].episodes[0].content_outline,
            "User Custom Outline"
        );
        assert_eq!(
            reloaded[0].episodes[0].status,
            EpisodeStatus::GeneratingScript
        );

        let _ = fs::remove_dir_all(&temp_dir);
    }

    fn dt(y: i32, m: u32, d: u32, h: u32, min: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(y, m, d)
            .unwrap()
            .and_hms_opt(h, min, 0)
            .unwrap()
    }

    #[test]
    fn select_next_due_episode_waits_before_scheduled_time_same_day() {
        let now = dt(2026, 12, 6, 10, 0);
        let plan = SeriesPlan {
            id: "plan-jit-time-wait".to_string(),
            name: "Same Day Wait Test".to_string(),
            request: PlanRequest {
                episodes_per_day: 1,
                ..PlanRequest::default()
            },
            episodes: vec![Episode {
                id: "ep-1".to_string(),
                index: 1,
                scheduled_date: "2026-12-06".to_string(),
                scheduled_time: "19:00".to_string(),
                status: EpisodeStatus::Planned,
                ..Episode::default()
            }],
            ..SeriesPlan::default()
        };

        match select_next_due_episode(&plan, now) {
            DueEpisodeDecision::WaitingForSchedule {
                next_episode_index,
                next_scheduled_at,
                ..
            } => {
                assert_eq!(next_episode_index, 1);
                assert_eq!(next_scheduled_at, "2026-12-06 19:00");
            }
            other => panic!("Expected WaitingForSchedule before 19:00, got {other:?}"),
        }
    }

    #[test]
    fn select_next_due_episode_picks_due_at_or_after_scheduled_time() {
        let now_exact = dt(2026, 12, 6, 19, 0);
        let now_after = dt(2026, 12, 6, 20, 15);
        let plan = SeriesPlan {
            id: "plan-jit-1".to_string(),
            name: "JIT Test".to_string(),
            request: PlanRequest {
                episodes_per_day: 1,
                ..PlanRequest::default()
            },
            episodes: vec![
                Episode {
                    id: "ep-1".to_string(),
                    index: 1,
                    scheduled_date: "2026-12-05".to_string(),
                    scheduled_time: "19:00".to_string(),
                    status: EpisodeStatus::Published,
                    published_at: Some("2026-12-05T19:00:00+07:00".to_string()),
                    ..Episode::default()
                },
                Episode {
                    id: "ep-2".to_string(),
                    index: 2,
                    scheduled_date: "2026-12-06".to_string(),
                    scheduled_time: "19:00".to_string(),
                    status: EpisodeStatus::Planned,
                    ..Episode::default()
                },
                Episode {
                    id: "ep-3".to_string(),
                    index: 3,
                    scheduled_date: "2026-12-07".to_string(),
                    scheduled_time: "19:00".to_string(),
                    status: EpisodeStatus::Planned,
                    ..Episode::default()
                },
            ],
            ..SeriesPlan::default()
        };

        assert_eq!(
            select_next_due_episode(&plan, now_exact),
            DueEpisodeDecision::Due("ep-2".to_string())
        );
        assert_eq!(
            select_next_due_episode(&plan, now_after),
            DueEpisodeDecision::Due("ep-2".to_string())
        );
    }

    #[test]
    fn select_next_due_episode_waits_for_future_schedule() {
        let now = dt(2026, 12, 6, 21, 0);
        let plan = SeriesPlan {
            id: "plan-jit-2".to_string(),
            name: "Future Series".to_string(),
            request: PlanRequest {
                episodes_per_day: 1,
                ..PlanRequest::default()
            },
            episodes: vec![
                Episode {
                    id: "ep-1".to_string(),
                    index: 1,
                    scheduled_date: "2026-12-07".to_string(),
                    scheduled_time: "20:00".to_string(),
                    status: EpisodeStatus::Planned,
                    ..Episode::default()
                },
                Episode {
                    id: "ep-2".to_string(),
                    index: 2,
                    scheduled_date: "2026-12-08".to_string(),
                    scheduled_time: "19:00".to_string(),
                    status: EpisodeStatus::Planned,
                    ..Episode::default()
                },
            ],
            ..SeriesPlan::default()
        };

        match select_next_due_episode(&plan, now) {
            DueEpisodeDecision::WaitingForSchedule {
                next_episode_index,
                next_scheduled_at,
                ..
            } => {
                assert_eq!(next_episode_index, 1);
                assert_eq!(next_scheduled_at, "2026-12-07 20:00");
            }
            other => panic!("Expected WaitingForSchedule, got {other:?}"),
        }
    }

    #[test]
    fn select_next_due_episode_respects_episodes_per_day_cap() {
        let now = dt(2026, 12, 6, 20, 0);
        let plan = SeriesPlan {
            id: "plan-jit-3".to_string(),
            name: "Daily Cap Series".to_string(),
            request: PlanRequest {
                episodes_per_day: 1,
                ..PlanRequest::default()
            },
            episodes: vec![
                Episode {
                    id: "ep-1".to_string(),
                    index: 1,
                    scheduled_date: "2026-12-06".to_string(),
                    scheduled_time: "08:00".to_string(),
                    status: EpisodeStatus::Published,
                    published_at: Some("2026-12-06T08:00:00+07:00".to_string()),
                    ..Episode::default()
                },
                Episode {
                    id: "ep-2".to_string(),
                    index: 2,
                    scheduled_date: "2026-12-06".to_string(),
                    scheduled_time: "19:00".to_string(),
                    status: EpisodeStatus::Planned,
                    ..Episode::default()
                },
            ],
            ..SeriesPlan::default()
        };

        match select_next_due_episode(&plan, now) {
            DueEpisodeDecision::WaitingForSchedule {
                next_episode_index,
                next_scheduled_at,
                reason,
            } => {
                assert_eq!(next_episode_index, 2);
                assert_eq!(next_scheduled_at, "2026-12-06 19:00");
                assert!(reason.contains("1/1"));
            }
            other => panic!("Expected WaitingForSchedule due to daily cap, got {other:?}"),
        }
    }

    #[test]
    fn select_next_due_episode_returns_all_completed() {
        let now = dt(2026, 12, 6, 20, 0);
        let plan = SeriesPlan {
            id: "plan-jit-4".to_string(),
            name: "Completed Series".to_string(),
            episodes: vec![
                Episode {
                    id: "ep-1".to_string(),
                    index: 1,
                    scheduled_date: "2026-12-05".to_string(),
                    status: EpisodeStatus::Published,
                    published_at: Some("2026-12-05T10:00:00+07:00".to_string()),
                    ..Episode::default()
                },
                Episode {
                    id: "ep-2".to_string(),
                    index: 2,
                    scheduled_date: "2026-12-06".to_string(),
                    status: EpisodeStatus::Published,
                    published_at: Some("2026-12-06T10:00:00+07:00".to_string()),
                    ..Episode::default()
                },
            ],
            ..SeriesPlan::default()
        };

        assert_eq!(
            select_next_due_episode(&plan, now),
            DueEpisodeDecision::AllCompleted
        );
    }

    #[test]
    fn select_next_due_episode_picks_video_ready_when_due() {
        let now = dt(2026, 12, 6, 19, 30);
        let plan = SeriesPlan {
            id: "plan-jit-vr".to_string(),
            name: "VideoReady Series".to_string(),
            request: PlanRequest {
                episodes_per_day: 1,
                ..PlanRequest::default()
            },
            episodes: vec![
                Episode {
                    id: "ep-vr-1".to_string(),
                    index: 1,
                    scheduled_date: "2026-12-06".to_string(),
                    scheduled_time: "19:00".to_string(),
                    status: EpisodeStatus::VideoReady,
                    video_path: Some("output/plan-jit-vr/ep01.mp4".to_string()),
                    ..Episode::default()
                },
                Episode {
                    id: "ep-2".to_string(),
                    index: 2,
                    scheduled_date: "2026-12-07".to_string(),
                    scheduled_time: "19:00".to_string(),
                    status: EpisodeStatus::Planned,
                    ..Episode::default()
                },
            ],
            ..SeriesPlan::default()
        };

        assert_eq!(
            select_next_due_episode(&plan, now),
            DueEpisodeDecision::Due("ep-vr-1".to_string())
        );

        // Before scheduled time on the same day, VideoReady still waits for its schedule.
        let before = dt(2026, 12, 6, 18, 0);
        match select_next_due_episode(&plan, before) {
            DueEpisodeDecision::WaitingForSchedule {
                next_episode_index,
                next_scheduled_at,
                ..
            } => {
                assert_eq!(next_episode_index, 1);
                assert_eq!(next_scheduled_at, "2026-12-06 19:00");
            }
            other => panic!("Expected WaitingForSchedule before 19:00, got {other:?}"),
        }
    }

    #[test]
    fn compute_exact_wait_duration_calculates_future_delay_and_daily_cap_midnight() {
        let now = dt(2026, 12, 6, 18, 0);
        let plan = SeriesPlan {
            id: "plan-wait-1".to_string(),
            name: "Wait Series".to_string(),
            request: PlanRequest {
                episodes_per_day: 1,
                ..PlanRequest::default()
            },
            episodes: vec![Episode {
                id: "ep-1".to_string(),
                index: 1,
                scheduled_date: "2026-12-06".to_string(),
                scheduled_time: "19:00".to_string(),
                status: EpisodeStatus::Planned,
                ..Episode::default()
            }],
            ..SeriesPlan::default()
        };

        // 18:00 -> 19:00 = 3600s + 1s safety margin = 3601s
        let wait = compute_exact_wait_duration(&plan, now, None);
        assert_eq!(wait, Duration::from_secs(3601));

        // When daily cap is already met today, sleeps until at least tomorrow 00:00:01
        let plan_capped = SeriesPlan {
            id: "plan-wait-2".to_string(),
            name: "Capped Series".to_string(),
            request: PlanRequest {
                episodes_per_day: 1,
                ..PlanRequest::default()
            },
            episodes: vec![
                Episode {
                    id: "ep-1".to_string(),
                    index: 1,
                    scheduled_date: "2026-12-06".to_string(),
                    scheduled_time: "08:00".to_string(),
                    status: EpisodeStatus::Published,
                    published_at: Some("2026-12-06T08:00:00+07:00".to_string()),
                    ..Episode::default()
                },
                Episode {
                    id: "ep-2".to_string(),
                    index: 2,
                    scheduled_date: "2026-12-06".to_string(),
                    scheduled_time: "19:00".to_string(),
                    status: EpisodeStatus::Planned,
                    ..Episode::default()
                },
            ],
            ..SeriesPlan::default()
        };

        // 18:00 -> next day 00:00:01 = 6h + 1s = 21601s (+ 1s buffer = 21602s)
        let wait_capped = compute_exact_wait_duration(&plan_capped, now, None);
        assert_eq!(wait_capped, Duration::from_secs(6 * 3600 + 2));
    }
}
