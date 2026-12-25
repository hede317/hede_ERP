//! 缓存与会话存储：默认内存（单实例开发），配置 `HEDE_ERP_REDIS_URL` 后使用 Redis（RESP 协议最小实现，零新增依赖）。
//! 统一承载：验证码、登录失败限流、在线会话、强制下线黑名单，供缓存监控页面统计。

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const CAPTCHA_PREFIX: &str = "hederp:captcha:";
pub const LOGIN_GUARD_PREFIX: &str = "hederp:loginguard:";
pub const SESSION_PREFIX: &str = "hederp:session:";
pub const REVOKED_PREFIX: &str = "hederp:revoked:";
pub const NONCE_PREFIX: &str = "hederp:nonce:";
pub const RATE_LIMIT_PREFIX: &str = "hederp:ratelimit:";
pub const IM_CHANNEL: &str = "hederp:im:messages";

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

#[derive(Clone)]
struct MemEntry {
    value: String,
    expires_at_ms: u64,
}

#[derive(Clone)]
enum Backend {
    Memory(Arc<Mutex<HashMap<String, MemEntry>>>),
    Redis(Arc<RedisClient>),
}

#[derive(Clone)]
pub struct CacheStore {
    backend: Backend,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
enum Resp {
    Simple(String),
    Error(String),
    Int(i64),
    Bulk(Option<String>),
    Array(Vec<Resp>),
}

#[derive(Debug)]
struct RedisClient {
    host: String,
    port: u16,
    password: Option<String>,
    db: u32,
    /// 长连接复用：此前每次命令都新建 TCP 连接，高频调用会堆积大量 TIME_WAIT 并拖垮端口转发。
    conn: Mutex<Option<BufReader<TcpStream>>>,
}

fn parse_redis_url(url: &str) -> Option<RedisClient> {
    let rest = url.trim().strip_prefix("redis://")?;
    let (auth, host_part) = match rest.rsplit_once('@') {
        Some((auth, host)) => (Some(auth), host),
        None => (None, rest),
    };
    let password = auth.and_then(|value| {
        if value.is_empty() {
            None
        } else {
            Some(
                value
                    .split_once(':')
                    .map(|(_, pass)| pass.to_string())
                    .unwrap_or_else(|| value.to_string()),
            )
        }
    });
    let (host_port, db) = match host_part.split_once('/') {
        Some((host_port, db)) => (host_port, db.parse::<u32>().unwrap_or(0)),
        None => (host_part, 0),
    };
    let (host, port) = match host_port.rsplit_once(':') {
        Some((host, port)) => (host.to_string(), port.parse::<u16>().ok()?),
        None => (host_port.to_string(), 6379),
    };
    if host.is_empty() {
        return None;
    }
    Some(RedisClient {
        host,
        port,
        password,
        db,
        conn: Mutex::new(None),
    })
}

fn write_command(stream: &mut TcpStream, args: &[&str]) -> Result<(), String> {
    let mut buf = Vec::new();
    buf.extend_from_slice(format!("*{}\r\n", args.len()).as_bytes());
    for arg in args {
        buf.extend_from_slice(format!("${}\r\n", arg.as_bytes().len()).as_bytes());
        buf.extend_from_slice(arg.as_bytes());
        buf.extend_from_slice(b"\r\n");
    }
    stream.write_all(&buf).map_err(|err| err.to_string())
}

fn read_resp(reader: &mut BufReader<TcpStream>) -> Result<Resp, String> {
    let mut line = String::new();
    reader.read_line(&mut line).map_err(|err| err.to_string())?;
    if line.is_empty() {
        return Err("empty redis reply".to_string());
    }
    let trimmed = line.trim_end_matches(['\r', '\n']);
    let (tag, rest) = trimmed.split_at(1);
    match tag {
        "+" => Ok(Resp::Simple(rest.to_string())),
        "-" => Ok(Resp::Error(rest.to_string())),
        ":" => Ok(Resp::Int(rest.parse::<i64>().unwrap_or(0))),
        "$" => {
            let len: i64 = rest.parse().map_err(|_| format!("bad bulk length: {rest}"))?;
            if len < 0 {
                return Ok(Resp::Bulk(None));
            }
            let mut buf = vec![0u8; (len as usize) + 2];
            reader.read_exact(&mut buf).map_err(|err| err.to_string())?;
            buf.truncate(len as usize);
            Ok(Resp::Bulk(Some(String::from_utf8_lossy(&buf).into_owned())))
        }
        "*" => {
            let count: i64 = rest.parse().map_err(|_| format!("bad array length: {rest}"))?;
            let mut items = Vec::new();
            for _ in 0..count.max(0) {
                items.push(read_resp(reader)?);
            }
            Ok(Resp::Array(items))
        }
        _ => Err(format!("unexpected redis reply: {trimmed}")),
    }
}

impl RedisClient {
    fn connect(&self) -> Result<BufReader<TcpStream>, String> {
        self.connect_with_read_timeout(Some(Duration::from_millis(1000)))
    }

    fn connect_subscriber(&self) -> Result<BufReader<TcpStream>, String> {
        // 订阅连接专职阻塞读取：不设置读超时，避免空闲 30 秒被误判为断线而反复重连。
        self.connect_with_read_timeout(None)
    }

    fn connect_with_read_timeout(&self, read_timeout: Option<Duration>) -> Result<BufReader<TcpStream>, String> {
        let addr = format!("{}:{}", self.host, self.port);
        let stream = TcpStream::connect(&addr).map_err(|err| format!("connect {addr}: {err}"))?;
        let _ = stream.set_read_timeout(read_timeout);
        let _ = stream.set_write_timeout(Some(Duration::from_millis(1000)));
        let _ = stream.set_nodelay(true);
        let mut reader = BufReader::new(stream);
        if let Some(password) = &self.password {
            Self::send_once(&mut reader, &["AUTH", password])?;
        }
        if self.db > 0 {
            let db_text = self.db.to_string();
            Self::send_once(&mut reader, &["SELECT", &db_text])?;
        }
        Ok(reader)
    }

    fn send_once(reader: &mut BufReader<TcpStream>, parts: &[&str]) -> Result<Resp, String> {
        write_command(reader.get_mut(), parts)?;
        let reply = read_resp(reader)?;
        match reply {
            Resp::Error(err) => Err(err),
            other => Ok(other),
        }
    }

    fn command(&self, args: &[&str]) -> Result<Resp, String> {
        let mut last_err = String::new();
        for attempt in 0..2 {
            let mut guard = self
                .conn
                .lock()
                .map_err(|_| "redis connection lock poisoned".to_string())?;
            if guard.is_none() {
                match self.connect() {
                    Ok(reader) => *guard = Some(reader),
                    Err(err) => {
                        last_err = err;
                        if attempt == 1 {
                            break;
                        }
                        continue;
                    }
                }
            }
            let result = Self::send_once(guard.as_mut().expect("redis connection"), args);
            match result {
                Ok(reply) => return Ok(reply),
                Err(err) => {
                    // 断连或协议错误后丢弃旧连接，下一轮重连重试一次。
                    *guard = None;
                    last_err = err;
                }
            }
        }
        Err(last_err)
    }

    fn get(&self, key: &str) -> Option<String> {
        match self.command(&["GET", key]) {
            Ok(Resp::Bulk(Some(value))) => Some(value),
            _ => None,
        }
    }

    fn set(&self, key: &str, value: &str, ttl_secs: u64) {
        let ttl = ttl_secs.max(1).to_string();
        if let Err(err) = self.command(&["SET", key, value, "EX", &ttl]) {
            tracing::warn!(%err, "redis SET failed, key={key}");
        }
    }

    fn del(&self, key: &str) {
        if let Err(err) = self.command(&["DEL", key]) {
            tracing::warn!(%err, "redis DEL failed, key={key}");
        }
    }

    fn keys(&self, prefix: &str) -> Vec<String> {
        let pattern = format!("{prefix}*");
        match self.command(&["KEYS", &pattern]) {
            Ok(Resp::Array(items)) => items
                .into_iter()
                .filter_map(|item| match item {
                    Resp::Bulk(Some(text)) => Some(text),
                    _ => None,
                })
                .collect(),
            _ => Vec::new(),
        }
    }
}

impl Default for CacheStore {
    fn default() -> Self {
        Self::memory()
    }
}

impl CacheStore {
    pub fn memory() -> Self {
        Self {
            backend: Backend::Memory(Arc::new(Mutex::new(HashMap::new()))),
        }
    }

    /// 读取 `HEDE_ERP_REDIS_URL`（形如 `redis://:password@127.0.0.1:6379/0`）并探测连接；
    /// 未配置或连接失败时自动回退内存存储（打 warn 日志）。
    pub fn from_env() -> Self {
        if let Ok(url) = std::env::var("HEDE_ERP_REDIS_URL") {
            let trimmed = url.trim();
            if !trimmed.is_empty() {
                match parse_redis_url(trimmed) {
                    Some(client) => {
                        let client = Arc::new(client);
                        match client.command(&["PING"]) {
                            Ok(_) => {
                                tracing::info!("cache backend: redis ({}:{})", client.host, client.port);
                                return Self {
                                    backend: Backend::Redis(client),
                                };
                            }
                            Err(err) => {
                                tracing::warn!(%err, "redis unavailable, falling back to memory cache");
                            }
                        }
                    }
                    None => tracing::warn!("invalid HEDE_ERP_REDIS_URL, falling back to memory cache"),
                }
            }
        }
        tracing::info!("cache backend: memory (set HEDE_ERP_REDIS_URL to use Redis)");
        Self::memory()
    }

    pub fn backend_name(&self) -> &'static str {
        match &self.backend {
            Backend::Memory(_) => "memory",
            Backend::Redis(_) => "redis",
        }
    }

    /// Redis PUBLISH（内存后端返回 false）；用于 IM 跨实例事件通知。
    pub fn publish(&self, channel: &str, payload: &str) -> bool {
        match &self.backend {
            Backend::Memory(_) => false,
            Backend::Redis(client) => match client.command(&["PUBLISH", channel, payload]) {
                Ok(Resp::Int(n)) => n > 0,
                Ok(_) => true,
                Err(err) => {
                    tracing::warn!(%err, "redis PUBLISH failed, channel={channel}");
                    false
                }
            },
        }
    }

    pub fn get(&self, key: &str) -> Option<String> {
        match &self.backend {
            Backend::Memory(store) => {
                let Ok(mut map) = store.lock() else {
                    return None;
                };
                let now = now_ms();
                if let Some(entry) = map.get(key) {
                    if entry.expires_at_ms > 0 && entry.expires_at_ms <= now {
                        map.remove(key);
                        return None;
                    }
                    return Some(entry.value.clone());
                }
                None
            }
            Backend::Redis(client) => client.get(key),
        }
    }

    pub fn set(&self, key: &str, value: &str, ttl_secs: u64) {
        match &self.backend {
            Backend::Memory(store) => {
                if let Ok(mut map) = store.lock() {
                    map.insert(
                        key.to_string(),
                        MemEntry {
                            value: value.to_string(),
                            expires_at_ms: now_ms() + ttl_secs.max(1) * 1000,
                        },
                    );
                }
            }
            Backend::Redis(client) => client.set(key, value, ttl_secs),
        }
    }

    pub fn del(&self, key: &str) {
        match &self.backend {
            Backend::Memory(store) => {
                if let Ok(mut map) = store.lock() {
                    map.remove(key);
                }
            }
            Backend::Redis(client) => client.del(key),
        }
    }

    pub fn keys(&self, prefix: &str) -> Vec<String> {
        match &self.backend {
            Backend::Memory(store) => {
                let Ok(mut map) = store.lock() else {
                    return Vec::new();
                };
                let now = now_ms();
                map.retain(|_, entry| entry.expires_at_ms == 0 || entry.expires_at_ms > now);
                let mut list: Vec<String> = map
                    .keys()
                    .filter(|key| key.starts_with(prefix))
                    .cloned()
                    .collect();
                list.sort();
                list
            }
            Backend::Redis(client) => {
                let mut list = client.keys(prefix);
                list.sort();
                list
            }
        }
    }

    pub fn delete_prefix(&self, prefix: &str) -> usize {
        let keys = self.keys(prefix);
        let count = keys.len();
        for key in keys {
            self.del(&key);
        }
        count
    }

    /// Day 15：SET NX（防重放 nonce）——key 不存在时写入并返回 true，已存在返回 false。
    /// Redis 使用 `SET key value EX ttl NX` 原子实现；内存后端同样按过期时间判断。
    pub fn set_nx(&self, key: &str, value: &str, ttl_secs: u64) -> bool {
        let ttl = ttl_secs.max(1);
        match &self.backend {
            Backend::Memory(store) => {
                let Ok(mut map) = store.lock() else {
                    return false;
                };
                let now = now_ms();
                if let Some(entry) = map.get(key) {
                    if entry.expires_at_ms == 0 || entry.expires_at_ms > now {
                        return false;
                    }
                }
                map.insert(
                    key.to_string(),
                    MemEntry {
                        value: value.to_string(),
                        expires_at_ms: now + ttl * 1000,
                    },
                );
                true
            }
            Backend::Redis(client) => {
                let ttl_text = ttl.to_string();
                matches!(
                    client.command(&["SET", key, value, "EX", &ttl_text, "NX"]),
                    Ok(Resp::Simple(_))
                )
            }
        }
    }

    /// Day 15：原子自增（限流计数）——首次写入设置过期时间，返回自增后的值。
    /// Redis 使用 `INCR` + 首次 `EXPIRE`；内存后端等价实现。
    pub fn incr(&self, key: &str, ttl_secs: u64) -> i64 {
        let ttl = ttl_secs.max(1);
        match &self.backend {
            Backend::Memory(store) => {
                let Ok(mut map) = store.lock() else {
                    return 0;
                };
                let now = now_ms();
                let current = match map.get(key) {
                    Some(item) if item.expires_at_ms == 0 || item.expires_at_ms > now => {
                        item.value.parse::<i64>().unwrap_or(0)
                    }
                    _ => 0,
                } + 1;
                map.insert(
                    key.to_string(),
                    MemEntry {
                        value: current.to_string(),
                        expires_at_ms: now + ttl * 1000,
                    },
                );
                current
            }
            Backend::Redis(client) => {
                let count = match client.command(&["INCR", key]) {
                    Ok(Resp::Int(value)) => value,
                    _ => 0,
                };
                if count == 1 {
                    let ttl_text = ttl.to_string();
                    let _ = client.command(&["EXPIRE", key, &ttl_text]);
                }
                count
            }
        }
    }
}

// ---------------------------------------------------------------------------
// 在线会话（JWT jti ↔ session 记录）与强制下线黑名单
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct SessionInfo {
    pub jti: String,
    pub user_id: i64,
    pub username: String,
    pub tenant_id: String,
    pub ip: String,
    pub login_time: String,
    pub last_seen: String,
    pub exp: i64,
}

impl CacheStore {
    pub fn save_session(&self, info: &SessionInfo, ttl_secs: u64) {
        if let Ok(text) = serde_json::to_string(info) {
            self.set(
                &format!("{SESSION_PREFIX}{}", info.jti),
                &text,
                ttl_secs.max(1),
            );
        }
    }

    pub fn get_session(&self, jti: &str) -> Option<SessionInfo> {
        let text = self.get(&format!("{SESSION_PREFIX}{jti}"))?;
        serde_json::from_str::<SessionInfo>(&text).ok()
    }

    /// 请求经过鉴权中间件时刷新会话 last_seen；若内存重启/会话缺失则按 JWT 声明补建。
    pub fn touch_session(&self, info: &SessionInfo) {
        let key = format!("{SESSION_PREFIX}{}", info.jti);
        let ttl = (info.exp - chrono::Utc::now().timestamp()).max(1) as u64;
        let mut current = self.get_session(&info.jti).unwrap_or_else(|| info.clone());
        current.last_seen = chrono::Utc::now().to_rfc3339();
        if let Ok(text) = serde_json::to_string(&current) {
            self.set(&key, &text, ttl);
        }
    }

    pub fn list_sessions(&self) -> Vec<SessionInfo> {
        let now = chrono::Utc::now().timestamp();
        let mut sessions: Vec<SessionInfo> = self
            .keys(SESSION_PREFIX)
            .into_iter()
            .filter_map(|key| self.get(&key))
            .filter_map(|text| serde_json::from_str::<SessionInfo>(&text).ok())
            .filter(|info| info.exp > now)
            .collect();
        sessions.sort_by(|a, b| b.login_time.cmp(&a.login_time).then_with(|| a.jti.cmp(&b.jti)));
        sessions
    }

    pub fn remove_session(&self, jti: &str) {
        self.del(&format!("{SESSION_PREFIX}{jti}"));
    }

    pub fn revoke(&self, jti: &str, ttl_secs: u64) {
        self.set(&format!("{REVOKED_PREFIX}{jti}"), "1", ttl_secs.max(1));
    }

    pub fn is_revoked(&self, jti: &str) -> bool {
        self.get(&format!("{REVOKED_PREFIX}{jti}")).is_some()
    }
}

/// 启动 IM 消息 Redis pubsub 订阅线程：收到频道消息写入 tokio broadcast，供本进程 SSE 连接即时推送。
/// 未配置 HEDE_ERP_REDIS_URL 时返回 false；断线自动重连并重新 SUBSCRIBE。
pub fn spawn_im_subscriber(channel: &str, tx: tokio::sync::broadcast::Sender<String>) -> bool {
    let Some(url) = std::env::var("HEDE_ERP_REDIS_URL").ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty()) else {
        return false;
    };
    let Some(client) = parse_redis_url(&url) else {
        tracing::warn!("invalid HEDE_ERP_REDIS_URL, IM pubsub disabled");
        return false;
    };
    let channel = channel.to_string();
    let spawn = std::thread::Builder::new().name("hede-im-redis-sub".to_string()).spawn(move || loop {
        match client.connect_subscriber() {
            Ok(mut reader) => {
                if let Err(err) = write_command(reader.get_mut(), &["SUBSCRIBE", &channel]) {
                    tracing::warn!(%err, "redis SUBSCRIBE write failed, retrying");
                    std::thread::sleep(Duration::from_secs(2));
                    continue;
                }
                tracing::info!(channel = %channel, "IM redis pubsub subscribed");
                loop {
                    match read_resp(&mut reader) {
                        Ok(Resp::Array(items)) if items.len() >= 3 => {
                            if let (Resp::Bulk(Some(kind)), Resp::Bulk(Some(payload))) = (&items[0], &items[2]) {
                                if kind == "message" {
                                    let _ = tx.send(payload.clone());
                                }
                            }
                        }
                        Ok(_) => {}
                        Err(err) => {
                            tracing::warn!(%err, "IM redis pubsub read ended, reconnecting");
                            break;
                        }
                    }
                }
                std::thread::sleep(Duration::from_millis(500));
            }
            Err(err) => {
                tracing::warn!(%err, "IM redis pubsub connect failed, retrying");
                std::thread::sleep(Duration::from_secs(2));
            }
        }
    });
    match spawn {
        Ok(_) => true,
        Err(err) => {
            tracing::warn!(%err, "IM redis pubsub thread spawn failed");
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_nx_allows_once_and_expires() {
        let cache = CacheStore::memory();
        assert!(cache.set_nx("hederp:nonce:u1:n1", "1", 60));
        assert!(!cache.set_nx("hederp:nonce:u1:n1", "1", 60));
        assert!(cache.set_nx("hederp:nonce:u1:n2", "1", 60));
        cache.del("hederp:nonce:u1:n1");
        assert!(cache.set_nx("hederp:nonce:u1:n1", "1", 60));
    }

    #[test]
    fn incr_counts_with_ttl() {
        let cache = CacheStore::memory();
        assert_eq!(cache.incr("hederp:ratelimit:u1:100", 60), 1);
        assert_eq!(cache.incr("hederp:ratelimit:u1:100", 60), 2);
        assert_eq!(cache.incr("hederp:ratelimit:u1:100", 60), 3);
        assert_eq!(cache.incr("hederp:ratelimit:u2:100", 60), 1);
    }
}
