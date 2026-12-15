use std::collections::HashSet;
use std::time::Duration;

use anyhow::{anyhow, Context, Result};
use chrono::{Local, NaiveDate, NaiveDateTime, NaiveTime, TimeZone};
use redis::aio::{MultiplexedConnection, PubSub};
use redis::streams::{StreamAutoClaimOptions, StreamAutoClaimReply, StreamReadOptions, StreamReadReply};
use redis::{AsyncCommands, ConnectionAddr, ConnectionInfo, IntoConnectionInfo, Script, Value};

use crate::logger::AppLogger;
use crate::models::{normalize_hh_mm, Episode, EpisodeStatus, SeriesPlan, DEFAULT_REDIS_URL};

pub const KEY_SCHEDULE_ZSET: &str = "yt:schedule";
pub const KEY_READY_STREAM: &str = "yt:ready";
pub const KEY_DLQ_STREAM: &str = "yt:dlq";
pub const CHANNEL_WAKE: &str = "yt:wake";
pub const CONSUMER_GROUP: &str = "yt-workers";

const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

/// Atomic Lua script that moves due scheduled jobs (`score <= now_ts`) from the
/// `yt:schedule` ZSET into the `yt:ready` Redis Stream using `ZREM` + `XADD`.
pub const PROMOTE_DUE_JOBS_LUA: &str = r#"
local zset_key = KEYS[1]
local stream_key = KEYS[2]
local now_ts = tonumber(ARGV[1])
local max_batch = tonumber(ARGV[2]) or 64

local due = redis.call('ZRANGEBYSCORE', zset_key, '-inf', now_ts, 'LIMIT', 0, max_batch)
local promoted = 0

for _, member in ipairs(due) do
    local removed = redis.call('ZREM', zset_key, member)
    if removed == 1 then
        local sep = string.find(member, ':', 1, true)
        local plan_id = ''
        local ep_id = member
        if sep then
            plan_id = string.sub(member, 1, sep - 1)
            ep_id = string.sub(member, sep + 1)
        end
        redis.call(
            'XADD',
            stream_key,
            '*',
            'member', member,
            'plan_id', plan_id,
            'episode_id', ep_id,
            'promoted_at', tostring(now_ts)
        )
        promoted = promoted + 1
    end
end

return promoted
"#;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadyJob {
    pub msg_id: String,
    pub plan_id: String,
    pub episode_id: String,
}

/// Formats a ZSET member key as `"{plan_id}:{episode_id}"`.
pub fn format_member(plan_id: &str, episode_id: &str) -> String {
    format!("{}:{}", plan_id.trim(), episode_id.trim())
}

/// Parses a ZSET member key `"{plan_id}:{episode_id}"` back into `(plan_id, episode_id)`.
pub fn parse_member(member: &str) -> Option<(String, String)> {
    let (plan_id, episode_id) = member.split_once(':')?;
    let plan_id = plan_id.trim();
    let episode_id = episode_id.trim();
    if plan_id.is_empty() || episode_id.is_empty() {
        return None;
    }
    Some((plan_id.to_string(), episode_id.to_string()))
}

/// Parses an episode's local `scheduled_date` + `scheduled_time` into a `NaiveDateTime`.
pub fn parse_episode_local_dt(ep: &Episode, fallback_date: NaiveDate) -> NaiveDateTime {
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

/// Converts an episode's scheduled local date+time into a UTC Unix timestamp (seconds)
/// for Redis ZSET scoring.
pub fn episode_scheduled_unix_ts(ep: &Episode, fallback_date: NaiveDate) -> i64 {
    let local_dt = parse_episode_local_dt(ep, fallback_date);
    local_naive_to_utc_timestamp(local_dt)
}

/// Converts a local `NaiveDateTime` into a UTC Unix timestamp (seconds),
/// gracefully handling DST transitions.
pub fn local_naive_to_utc_timestamp(local_dt: NaiveDateTime) -> i64 {
    match Local.from_local_datetime(&local_dt) {
        chrono::LocalResult::Single(dt) => dt.timestamp(),
        chrono::LocalResult::Ambiguous(earliest, _) => earliest.timestamp(),
        chrono::LocalResult::None => local_dt.and_utc().timestamp(),
    }
}

/// Returns a safe, credential-free endpoint label for logs (NEVER contains passwords).
pub fn safe_endpoint_label(info: &ConnectionInfo) -> String {
    let addr = match &info.addr {
        ConnectionAddr::Tcp(host, port) => format!("{host}:{port}"),
        ConnectionAddr::TcpTls { host, port, .. } => format!("tls://{host}:{port}"),
        ConnectionAddr::Unix(path) => path.display().to_string(),
    };
    if info.redis.db != 0 {
        format!("{addr}/db{}", info.redis.db)
    } else {
        addr
    }
}

/// Builds a `redis::ConnectionInfo` from a user-provided URL and optional password.
///
/// - Falls back to `DEFAULT_REDIS_URL` if `url` is blank.
/// - Automatically prepends `redis://` when the scheme is omitted.
/// - Applies `password` (when non-empty) without ever logging or exposing it.
pub fn build_redis_connection_info(url: &str, password: &str) -> Result<ConnectionInfo> {
    let trimmed = url.trim();
    let normalized = if trimmed.is_empty() {
        DEFAULT_REDIS_URL.to_string()
    } else if trimmed.starts_with("redis://")
        || trimmed.starts_with("rediss://")
        || trimmed.starts_with("unix://")
        || trimmed.starts_with("redis+unix://")
    {
        trimmed.to_string()
    } else {
        format!("redis://{trimmed}")
    };

    let mut info = normalized
        .into_connection_info()
        .map_err(|_| anyhow!("URL Redis không hợp lệ. Ví dụ hợp lệ: redis://127.0.0.1:6379"))?;

    if !password.is_empty() {
        info.redis.password = Some(password.to_string());
    }

    Ok(info)
}

/// Tests connectivity to Redis by opening an async connection, sending `PING`,
/// and reading the server version. Never logs raw passwords.
pub async fn test_connection(url: &str, password: &str, logger: &AppLogger) -> Result<String> {
    let info = build_redis_connection_info(url, password)?;
    let endpoint = safe_endpoint_label(&info);
    logger.step("RedisMQ", format!("Đang kiểm tra kết nối Redis tại {endpoint}..."));

    let client = redis::Client::open(info)
        .map_err(|err| anyhow!("Không thể khởi tạo Redis client cho {endpoint}: {err}"))?;

    let mut conn = tokio::time::timeout(CONNECT_TIMEOUT, client.get_multiplexed_async_connection())
        .await
        .map_err(|_| anyhow!("Hết thời gian chờ kết nối Redis tại {endpoint} (5s)."))?
        .map_err(|err| anyhow!("Kết nối Redis tại {endpoint} thất bại: {err}"))?;

    let pong: String = tokio::time::timeout(CONNECT_TIMEOUT, redis::cmd("PING").query_async(&mut conn))
        .await
        .map_err(|_| anyhow!("Redis tại {endpoint} không phản hồi PING (timeout 5s)."))?
        .map_err(|err| anyhow!("Lệnh PING tới Redis tại {endpoint} thất bại: {err}"))?;

    let version = redis::cmd("INFO")
        .arg("server")
        .query_async::<String>(&mut conn)
        .await
        .ok()
        .and_then(|raw| {
            raw.lines()
                .find_map(|line| line.strip_prefix("redis_version:").map(|v| v.trim().to_string()))
        });

    let summary = match version {
        Some(ver) if !ver.is_empty() => {
            format!("Kết nối Redis thành công ({pong} — Redis {ver} tại {endpoint}).")
        }
        _ => format!("Kết nối Redis thành công ({pong} tại {endpoint})."),
    };

    logger.success("RedisMQ", &summary);
    Ok(summary)
}

/// RedisMQ client backing Just-in-Time delayed job scheduling via:
/// - `yt:schedule` (Sorted Set / ZSET): delayed episodes scored by UTC Unix timestamp
/// - `yt:ready` (Redis Stream + Consumer Group `yt-workers`): due episodes ready to run
/// - `yt:dlq` (Redis Stream): dead-letter queue for failed episodes
/// - `yt:wake` (Pub/Sub channel): instant wakeup when schedules change
pub struct RedisMq {
    client: redis::Client,
    conn: MultiplexedConnection,
    endpoint: String,
}

impl RedisMq {
    /// Connects to Redis and ensures the `yt-workers` consumer group exists on `yt:ready`.
    pub async fn connect(url: &str, password: &str) -> Result<Self> {
        let info = build_redis_connection_info(url, password)?;
        let endpoint = safe_endpoint_label(&info);
        let client = redis::Client::open(info)
            .map_err(|err| anyhow!("Không thể khởi tạo Redis client cho {endpoint}: {err}"))?;

        let mut conn =
            tokio::time::timeout(CONNECT_TIMEOUT, client.get_multiplexed_async_connection())
                .await
                .map_err(|_| anyhow!("Hết thời gian kết nối Redis tại {endpoint} (5s)."))?
                .map_err(|err| anyhow!("Không thể kết nối Redis tại {endpoint}: {err}"))?;

        Self::ensure_consumer_group(&mut conn).await?;

        Ok(Self {
            client,
            conn,
            endpoint,
        })
    }

    pub fn endpoint(&self) -> &str {
        &self.endpoint
    }

    async fn ensure_consumer_group(conn: &mut MultiplexedConnection) -> Result<()> {
        let res: redis::RedisResult<String> = redis::cmd("XGROUP")
            .arg("CREATE")
            .arg(KEY_READY_STREAM)
            .arg(CONSUMER_GROUP)
            .arg("0")
            .arg("MKSTREAM")
            .query_async(conn)
            .await;

        match res {
            Ok(_) => Ok(()),
            Err(err) if err.to_string().contains("BUSYGROUP") => Ok(()),
            Err(err) => Err(anyhow!(
                "Không thể tạo consumer group '{CONSUMER_GROUP}' trên '{KEY_READY_STREAM}': {err}"
            )),
        }
    }

    /// Opens a dedicated async Pub/Sub connection subscribed to `yt:wake`.
    pub async fn subscribe_wake(&self) -> Result<PubSub> {
        let mut pubsub = tokio::time::timeout(CONNECT_TIMEOUT, self.client.get_async_pubsub())
            .await
            .map_err(|_| anyhow!("Hết thời gian mở Pub/Sub tới Redis tại {}.", self.endpoint))?
            .map_err(|err| anyhow!("Không thể mở Pub/Sub tới Redis tại {}: {err}", self.endpoint))?;

        pubsub
            .subscribe(CHANNEL_WAKE)
            .await
            .with_context(|| format!("Không thể subscribe kênh '{CHANNEL_WAKE}'"))?;
        Ok(pubsub)
    }

    /// Syncs all `Planned`/`VideoReady`/`Failed` episodes of `plan` into `yt:schedule`,
    /// removes `Published` or deleted episodes belonging to `plan`, and publishes `"wake"`
    /// to `yt:wake`.
    pub async fn sync_plan_schedule(&mut self, plan: &SeriesPlan) -> Result<usize> {
        let today = Local::now().date_naive();
        let plan_prefix = format!("{}:", plan.id.trim());

        let mut active_members: HashSet<String> = HashSet::new();
        let mut pipe = redis::pipe();

        for ep in &plan.episodes {
            let member = format_member(&plan.id, &ep.id);
            match ep.status {
                EpisodeStatus::Planned | EpisodeStatus::VideoReady | EpisodeStatus::Failed => {
                    let score = episode_scheduled_unix_ts(ep, today) as f64;
                    pipe.zadd(KEY_SCHEDULE_ZSET, &member, score).ignore();
                    active_members.insert(member);
                }
                EpisodeStatus::Published => {
                    pipe.zrem(KEY_SCHEDULE_ZSET, &member).ignore();
                }
                _ => {
                    // In-progress episodes should not sit in delayed schedule.
                    pipe.zrem(KEY_SCHEDULE_ZSET, &member).ignore();
                }
            }
        }

        // Clean up any stale members of this plan that were deleted from SQLite.
        let existing_members: Vec<String> = self
            .conn
            .zrange(KEY_SCHEDULE_ZSET, 0, -1)
            .await
            .context("Không thể đọc danh sách yt:schedule để đồng bộ")?;
        for member in existing_members {
            if member.starts_with(&plan_prefix) && !active_members.contains(&member) {
                pipe.zrem(KEY_SCHEDULE_ZSET, member).ignore();
            }
        }

        pipe.publish(CHANNEL_WAKE, "wake").ignore();
        pipe.query_async::<()>(&mut self.conn)
            .await
            .context("Không thể đồng bộ lịch đăng vào Redis yt:schedule")?;

        Ok(active_members.len())
    }

    /// Removes a specific episode member from `yt:schedule`.
    pub async fn remove_episode_from_schedule(
        &mut self,
        plan_id: &str,
        episode_id: &str,
    ) -> Result<()> {
        let member = format_member(plan_id, episode_id);
        let _: i64 = self
            .conn
            .zrem(KEY_SCHEDULE_ZSET, member)
            .await
            .context("Không thể xóa episode khỏi yt:schedule")?;
        Ok(())
    }

    /// Publishes a `"wake"` signal to `yt:wake` so sleeping workers re-evaluate immediately.
    pub async fn publish_wake(&mut self) -> Result<()> {
        let _: i64 = self
            .conn
            .publish(CHANNEL_WAKE, "wake")
            .await
            .context("Không thể gửi tín hiệu wake qua yt:wake")?;
        Ok(())
    }

    /// Returns the earliest scheduled Unix timestamp across `yt:schedule`
    /// (`ZRANGE yt:schedule 0 0 WITHSCORES`), enabling exact sleep with 0 polling.
    pub async fn next_scheduled_timestamp(&mut self) -> Result<Option<i64>> {
        let entries: Vec<(String, f64)> = self
            .conn
            .zrange_withscores(KEY_SCHEDULE_ZSET, 0, 0)
            .await
            .context("Không thể đọc lịch sớm nhất từ yt:schedule")?;
        Ok(entries.into_iter().next().map(|(_, score)| score as i64))
    }

    /// Returns the earliest scheduled Unix timestamp in `yt:schedule` belonging to `plan_id`.
    pub async fn next_scheduled_timestamp_for_plan(
        &mut self,
        plan_id: &str,
    ) -> Result<Option<i64>> {
        let prefix = format!("{}:", plan_id.trim());
        let entries: Vec<(String, f64)> = self
            .conn
            .zrange_withscores(KEY_SCHEDULE_ZSET, 0, -1)
            .await
            .context("Không thể đọc lịch của series từ yt:schedule")?;
        Ok(entries
            .into_iter()
            .find(|(member, _)| member.starts_with(&prefix))
            .map(|(_, score)| score as i64))
    }

    /// Atomically moves due jobs (`score <= now_ts`) from `yt:schedule` to `yt:ready`
    /// via Lua (`ZREM` + `XADD`). Returns the number of promoted jobs.
    pub async fn promote_due_jobs(&mut self, now_ts: i64) -> Result<usize> {
        let promoted: i64 = Script::new(PROMOTE_DUE_JOBS_LUA)
            .key(KEY_SCHEDULE_ZSET)
            .key(KEY_READY_STREAM)
            .arg(now_ts)
            .arg(64i64)
            .invoke_async(&mut self.conn)
            .await
            .context("Lỗi chạy Lua script promote_due_jobs trên Redis")?;
        Ok(promoted.max(0) as usize)
    }

    /// Consumes a single ready job from `yt:ready` via consumer group `yt-workers`.
    /// When `block_ms == 0`, performs a non-blocking read; otherwise blocks up to `block_ms`.
    pub async fn consume_ready_job(
        &mut self,
        consumer_name: &str,
        block_ms: usize,
    ) -> Result<Option<ReadyJob>> {
        let mut opts = StreamReadOptions::default()
            .group(CONSUMER_GROUP, consumer_name)
            .count(1);
        if block_ms > 0 {
            opts = opts.block(block_ms);
        }

        let reply: StreamReadReply = self
            .conn
            .xread_options(&[KEY_READY_STREAM], &[">"], &opts)
            .await
            .context("Lỗi đọc job từ Redis Stream yt:ready")?;

        for stream_key in reply.keys {
            for stream_id in stream_key.ids {
                if let Some(job) = parse_stream_entry(&stream_id.id, &stream_id.map) {
                    return Ok(Some(job));
                }
            }
        }

        Ok(None)
    }

    /// Acknowledges a completed job in `yt-workers` and removes the processed entry from `yt:ready`.
    pub async fn ack_job(&mut self, msg_id: &str) -> Result<()> {
        let _: i64 = self
            .conn
            .xack(KEY_READY_STREAM, CONSUMER_GROUP, &[msg_id])
            .await
            .context("Lỗi XACK job trên yt:ready")?;
        let _: i64 = self
            .conn
            .xdel(KEY_READY_STREAM, &[msg_id])
            .await
            .unwrap_or(0);
        Ok(())
    }

    /// Reclaims pending stale jobs in `yt:ready` that exceeded `min_idle_ms` using `XAUTOCLAIM`.
    pub async fn reclaim_stale_jobs(
        &mut self,
        consumer_name: &str,
        min_idle_ms: usize,
        count: usize,
    ) -> Result<Vec<ReadyJob>> {
        let opts = StreamAutoClaimOptions::default().count(count.max(1));
        let reply: StreamAutoClaimReply = self
            .conn
            .xautoclaim_options(
                KEY_READY_STREAM,
                CONSUMER_GROUP,
                consumer_name,
                min_idle_ms,
                "0-0",
                opts,
            )
            .await
            .context("Lỗi XAUTOCLAIM trên yt:ready")?;

        let mut jobs = Vec::new();
        for stream_id in reply.claimed {
            if let Some(job) = parse_stream_entry(&stream_id.id, &stream_id.map) {
                jobs.push(job);
            }
        }
        Ok(jobs)
    }

    /// Pushes a failed job record to the Dead-Letter Queue (`yt:dlq`).
    pub async fn push_dlq(
        &mut self,
        plan_id: &str,
        episode_id: &str,
        error_msg: &str,
    ) -> Result<String> {
        let failed_at = Local::now().timestamp().to_string();
        let entry_id: String = self
            .conn
            .xadd(
                KEY_DLQ_STREAM,
                "*",
                &[
                    ("plan_id", plan_id),
                    ("episode_id", episode_id),
                    ("error", error_msg),
                    ("failed_at", failed_at.as_str()),
                ],
            )
            .await
            .context("Lỗi ghi job vào Dead-Letter Queue yt:dlq")?;
        Ok(entry_id)
    }
}

fn value_to_string(v: &Value) -> Option<String> {
    match v {
        Value::BulkString(bytes) => String::from_utf8(bytes.clone()).ok(),
        Value::SimpleString(s) => Some(s.clone()),
        Value::Int(i) => Some(i.to_string()),
        _ => None,
    }
}

fn parse_stream_entry(
    msg_id: &str,
    map: &std::collections::HashMap<String, Value>,
) -> Option<ReadyJob> {
    let plan_id = map.get("plan_id").and_then(value_to_string);
    let episode_id = map.get("episode_id").and_then(value_to_string);

    if let (Some(p), Some(e)) = (plan_id, episode_id) {
        if !p.trim().is_empty() && !e.trim().is_empty() {
            return Some(ReadyJob {
                msg_id: msg_id.to_string(),
                plan_id: p,
                episode_id: e,
            });
        }
    }

    let member = map.get("member").and_then(value_to_string)?;
    let (p, e) = parse_member(&member)?;
    Some(ReadyJob {
        msg_id: msg_id.to_string(),
        plan_id: p,
        episode_id: e,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_and_parse_member_roundtrip_and_validation() {
        let member = format_member("plan-abc", "ep-01");
        assert_eq!(member, "plan-abc:ep-01");
        assert_eq!(
            parse_member(&member),
            Some(("plan-abc".to_string(), "ep-01".to_string()))
        );

        // Trims surrounding whitespace
        assert_eq!(
            format_member("  plan-1 ", " ep-2  "),
            "plan-1:ep-2"
        );
        // Rejects malformed members
        assert_eq!(parse_member("no-separator"), None);
        assert_eq!(parse_member(":only-ep"), None);
        assert_eq!(parse_member("only-plan:"), None);
        assert_eq!(parse_member(" : "), None);
    }

    #[test]
    fn build_redis_connection_info_handles_defaults_scheme_and_password() {
        // Blank URL falls back to DEFAULT_REDIS_URL without password
        let info = build_redis_connection_info("", "").expect("default url should parse");
        assert_eq!(info.redis.password, None);
        assert_eq!(safe_endpoint_label(&info), "127.0.0.1:6379");

        // Host:port without scheme auto-prepends redis://
        let info_no_scheme =
            build_redis_connection_info("127.0.0.1:6380/3", "placeholder-test-pw")
                .expect("host:port without scheme should parse");
        assert_eq!(
            info_no_scheme.redis.password.as_deref(),
            Some("placeholder-test-pw")
        );
        assert_eq!(info_no_scheme.redis.db, 3);
        let label = safe_endpoint_label(&info_no_scheme);
        assert_eq!(label, "127.0.0.1:6380/db3");
        assert!(
            !label.contains("placeholder-test-pw"),
            "safe_endpoint_label must never leak password"
        );

        // Invalid URL produces a clean error without leaking password
        let err = build_redis_connection_info("redis://[::1:bad-port", "secret-val")
            .expect_err("malformed url should fail");
        assert!(!err.to_string().contains("secret-val"));
    }

    #[test]
    fn episode_scheduled_unix_ts_orders_chronologically() {
        let fallback = NaiveDate::from_ymd_opt(2026, 12, 10).unwrap();
        let ep_early = Episode {
            scheduled_date: "2026-12-10".to_string(),
            scheduled_time: "09:00".to_string(),
            ..Episode::default()
        };
        let ep_late = Episode {
            scheduled_date: "2026-12-10".to_string(),
            scheduled_time: "19:30".to_string(),
            ..Episode::default()
        };
        let ep_next_day = Episode {
            scheduled_date: "2026-12-11".to_string(),
            scheduled_time: "08:00".to_string(),
            ..Episode::default()
        };

        let ts_early = episode_scheduled_unix_ts(&ep_early, fallback);
        let ts_late = episode_scheduled_unix_ts(&ep_late, fallback);
        let ts_next = episode_scheduled_unix_ts(&ep_next_day, fallback);

        assert!(ts_early < ts_late);
        assert!(ts_late < ts_next);
        assert_eq!(ts_late - ts_early, 10 * 3600 + 30 * 60);
    }

    #[test]
    fn promote_due_jobs_lua_script_contains_atomic_zrem_and_xadd() {
        assert!(PROMOTE_DUE_JOBS_LUA.contains("ZRANGEBYSCORE"));
        assert!(PROMOTE_DUE_JOBS_LUA.contains("ZREM"));
        assert!(PROMOTE_DUE_JOBS_LUA.contains("XADD"));
        assert!(PROMOTE_DUE_JOBS_LUA.contains("KEYS[1]"));
        assert!(PROMOTE_DUE_JOBS_LUA.contains("KEYS[2]"));
    }

    #[test]
    fn parse_stream_entry_handles_explicit_fields_and_member_fallback() {
        let mut map = std::collections::HashMap::new();
        map.insert(
            "plan_id".to_string(),
            Value::BulkString(b"plan-1".to_vec()),
        );
        map.insert(
            "episode_id".to_string(),
            Value::BulkString(b"ep-2".to_vec()),
        );

        let job = parse_stream_entry("1700000000000-0", &map).expect("should parse explicit fields");
        assert_eq!(job.msg_id, "1700000000000-0");
        assert_eq!(job.plan_id, "plan-1");
        assert_eq!(job.episode_id, "ep-2");

        let mut fallback_map = std::collections::HashMap::new();
        fallback_map.insert(
            "member".to_string(),
            Value::SimpleString("plan-9:ep-99".to_string()),
        );
        let job2 =
            parse_stream_entry("1700000000001-0", &fallback_map).expect("should parse member fallback");
        assert_eq!(job2.plan_id, "plan-9");
        assert_eq!(job2.episode_id, "ep-99");
    }
}
