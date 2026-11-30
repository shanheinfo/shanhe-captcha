//! 山河验证码服务端（Rust）。零第三方依赖。
//!
//! 判定口径与 backend-go 一致：缺口坐标不出服务端、每图限次、轨迹与行为校验、
//! 可选 PoW 与第二道无图滑块、一次性票据绑定客户端。
//!
//! 接入方式：把 HTTP 请求转成 [`HttpRequest`] 调 [`Captcha::handle`]，
//! 业务接口在执行动作前调 [`Captcha::consume_ticket_for`] 消费票据。
//! 自带示例：`cargo run --example server`。

pub mod behavior;
pub mod http;
pub mod image;
pub mod jpeg;
pub mod json;
pub mod png;
pub mod rand;
pub mod ratelimit;
pub mod sha256;
pub mod store;
pub mod types;
mod verify;

use std::net::IpAddr;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, SystemTime};

pub use behavior::BehaviorConfig;
pub use ratelimit::{MemoryRateLimiter, RateLimitConfig, RateLimiter};
pub use store::{MemoryStore, Store};
pub use types::*;

use image::{GenRequest, GenResult};
use json::{obj, s, J};
use rand::Prng;

pub const VERSION: &str = "0.1.0";

pub type Generator = Arc<dyn Fn(&GenRequest, &mut Prng) -> GenResult + Send + Sync>;
pub type EventFn = Arc<dyn Fn(Event) + Send + Sync>;

#[derive(Clone, Copy, Debug, Default)]
pub struct PoWConfig {
    pub enabled: bool,
    pub bits: u32,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct SecondGateConfig {
    pub enabled: bool,
}

/// 配置。直接 `Config::default()` 时校验开关都是关的，从默认值改。
#[derive(Clone)]
pub struct Config {
    pub prefix: String,
    pub width: usize,
    pub height: usize,
    pub piece_size: usize,
    /// 假缺口数量，默认 3，最大 3；0 关闭。第一个优先与真缺口同排。
    pub decoys: usize,
    pub tolerance: i64,
    pub challenge_ttl: Duration,
    pub ticket_ttl: Duration,
    pub min_solve_duration: Duration,
    pub attempts_per_challenge: u32,
    pub bind_to_client: bool,
    pub client_ip_prefix_v4: u8,
    pub client_ip_prefix_v6: u8,
    pub trust_proxy_headers: bool,
    /// 非空时只信任这些网段发来的 X-Forwarded-For，从右往左取第一个不在网段内的 IP。
    pub trusted_proxy_cidrs: Vec<String>,
    pub verify_trail: bool,
    pub min_trail_points: usize,
    pub max_trail_points: usize,
    pub max_speed_px_per_ms: f64,
    pub max_body_bytes: usize,
    pub max_concurrent_generations: usize,
    pub allow_origins: Vec<String>,
    pub allow_headers: Vec<String>,
    pub rate_limit: RateLimitConfig,
    pub limiter: Option<Arc<dyn RateLimiter>>,
    pub pow: PoWConfig,
    pub behavior: BehaviorConfig,
    pub second_gate: SecondGateConfig,
    pub store: Option<Arc<dyn Store>>,
    pub generator: Option<Generator>,
    pub debug: bool,
    pub on_event: Option<EventFn>,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            prefix: "/captcha".into(),
            width: 320,
            height: 160,
            piece_size: 48,
            decoys: 3,
            tolerance: 4,
            challenge_ttl: Duration::from_secs(90),
            ticket_ttl: Duration::from_secs(60),
            min_solve_duration: Duration::from_millis(250),
            attempts_per_challenge: 1,
            bind_to_client: true,
            client_ip_prefix_v4: 24,
            client_ip_prefix_v6: 64,
            trust_proxy_headers: false,
            trusted_proxy_cidrs: Vec::new(),
            verify_trail: true,
            min_trail_points: 8,
            max_trail_points: 3000,
            max_speed_px_per_ms: 10.0,
            max_body_bytes: 128 << 10,
            max_concurrent_generations: 0,
            allow_origins: Vec::new(),
            allow_headers: Vec::new(),
            rate_limit: RateLimitConfig::default(),
            limiter: None,
            pow: PoWConfig { enabled: true, bits: 18 },
            behavior: BehaviorConfig::default(),
            second_gate: SecondGateConfig::default(),
            store: None,
            generator: None,
            debug: false,
            on_event: None,
        }
    }
}

impl Config {
    fn normalize(&mut self) {
        if self.prefix.is_empty() {
            self.prefix = "/captcha".into();
        }
        if !self.prefix.starts_with('/') {
            self.prefix = format!("/{}", self.prefix);
        }
        if self.width == 0 {
            self.width = 320;
        }
        if self.height == 0 {
            self.height = 160;
        }
        if self.piece_size == 0 {
            self.piece_size = 48;
        }
        if self.piece_size > self.height - 16 {
            self.piece_size = self.height - 16;
        }
        self.decoys = self.decoys.min(3);
        self.tolerance = self.tolerance.max(0);
        if self.challenge_ttl.is_zero() {
            self.challenge_ttl = Duration::from_secs(90);
        }
        if self.ticket_ttl.is_zero() {
            self.ticket_ttl = Duration::from_secs(60);
        }
        if self.min_solve_duration.is_zero() {
            self.min_solve_duration = Duration::from_millis(250);
        }
        if self.attempts_per_challenge == 0 {
            self.attempts_per_challenge = 1;
        }
        if self.client_ip_prefix_v4 == 0 || self.client_ip_prefix_v4 > 32 {
            self.client_ip_prefix_v4 = 24;
        }
        if self.client_ip_prefix_v6 == 0 || self.client_ip_prefix_v6 > 128 {
            self.client_ip_prefix_v6 = 64;
        }
        if self.min_trail_points == 0 {
            self.min_trail_points = 8;
        }
        if self.max_trail_points == 0 {
            self.max_trail_points = 3000;
        }
        if self.max_speed_px_per_ms <= 0.0 {
            self.max_speed_px_per_ms = 10.0;
        }
        if self.max_body_bytes == 0 {
            self.max_body_bytes = 128 << 10;
        }
        if self.behavior.min_score <= 0 || self.behavior.min_score > 100 {
            self.behavior.min_score = 45;
        }
        if self.max_concurrent_generations == 0 {
            self.max_concurrent_generations = std::thread::available_parallelism()
                .map(|n| n.get())
                .unwrap_or(4)
                .max(4);
        }
        if self.rate_limit.burst == 0 {
            self.rate_limit.burst = 8;
        }
        if self.rate_limit.refill_per_second <= 0.0 {
            self.rate_limit.refill_per_second = 0.5;
        }
        if self.rate_limit.max_keys == 0 {
            self.rate_limit.max_keys = 10000;
        }
        if self.pow.enabled && self.pow.bits == 0 {
            self.pow.bits = 18;
        }
        // 前端求解器按 32 位前导零实现。
        self.pow.bits = self.pow.bits.min(32);
    }
}

/// 框架无关的请求描述。headers 名字不区分大小写。
#[derive(Clone, Debug, Default)]
pub struct HttpRequest {
    pub method: String,
    pub path: String,
    pub headers: Vec<(String, String)>,
    /// 对端 IP，不含端口。
    pub remote_addr: String,
    pub body: Vec<u8>,
}

impl HttpRequest {
    pub fn header(&self, name: &str) -> &str {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
            .unwrap_or("")
    }
    pub fn header_values(&self, name: &str) -> Vec<&str> {
        self.headers
            .iter()
            .filter(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
            .collect()
    }
}

#[derive(Clone, Debug)]
pub struct HttpResponse {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl HttpResponse {
    pub fn json(status: u16, v: J) -> HttpResponse {
        HttpResponse {
            status,
            headers: vec![("Content-Type".into(), "application/json; charset=utf-8".into())],
            body: v.dump().into_bytes(),
        }
    }
}

const CH_PREFIX: &str = "sc:ch:";
const TK_PREFIX: &str = "sc:tk:";

/// 验证码实例。线程安全，可共享。
pub struct Captcha {
    cfg: Config,
    store: Arc<dyn Store>,
    rl: Arc<dyn RateLimiter>,
    owns_store: bool,
    rnd: Mutex<Prng>,
    gen: Arc<(Mutex<usize>, Condvar)>,
    trusted_proxies: Vec<(IpAddr, u8)>,
}

impl Captcha {
    pub fn new(mut cfg: Config) -> Result<Captcha, String> {
        let owns_store = cfg.store.is_none();
        cfg.normalize();
        let mut trusted_proxies = Vec::new();
        for cidr in &cfg.trusted_proxy_cidrs {
            let cidr = cidr.trim();
            if cidr.is_empty() {
                continue;
            }
            let (ip, bits) = parse_cidr(cidr).ok_or_else(|| format!("shanhe-captcha: bad trusted_proxy_cidrs {:?}", cidr))?;
            trusted_proxies.push((ip, bits));
        }
        let store = cfg.store.clone().unwrap_or_else(|| Arc::new(MemoryStore::new()));
        let rl = cfg.limiter.clone().unwrap_or_else(|| Arc::new(MemoryRateLimiter::new(cfg.rate_limit)));
        Ok(Captcha {
            cfg,
            store,
            rl,
            owns_store,
            rnd: Mutex::new(Prng::from_system()),
            gen: Arc::new((Mutex::new(0), Condvar::new())),
            trusted_proxies,
        })
    }

    pub fn config(&self) -> &Config {
        &self.cfg
    }

    pub fn store(&self) -> &Arc<dyn Store> {
        &self.store
    }

    /// 只关闭内部创建的存储；外部传入的由调用方自己管。
    pub fn close(&self) {
        if self.owns_store {
            self.store.close();
        }
    }

    fn emit(&self, e: Event) {
        if let Some(f) = &self.cfg.on_event {
            f(e);
        }
    }

    fn log_err(&self, msg: &str) {
        if self.cfg.debug {
            eprintln!("shanhe-captcha: {}", msg);
        }
    }

    /// 客户端指纹：IP 段 + UA + 设备 ID 的哈希前 12 字节。
    pub fn client_key(&self, r: &HttpRequest) -> String {
        let ip_part = self.prefix_ip(&self.client_ip(r));
        let material = format!("{}|{}|{}", ip_part, r.header("User-Agent"), r.header("X-Captcha-Client"));
        sha256::hex(&sha256::sha256(material.as_bytes()))[..24].to_string()
    }

    fn ip_key(&self, r: &HttpRequest) -> String {
        self.prefix_ip(&self.client_ip(r))
    }

    fn client_ip(&self, r: &HttpRequest) -> String {
        let remote = r.remote_addr.clone();
        if !self.trusted_proxies.is_empty() {
            if !ip_in_nets(&remote, &self.trusted_proxies) {
                return remote;
            }
            for line in r.header_values("X-Forwarded-For") {
                let entries: Vec<&str> = line.split(',').collect();
                for entry in entries.iter().rev() {
                    let ip = entry.trim();
                    if ip.parse::<IpAddr>().is_ok() && !ip_in_nets(ip, &self.trusted_proxies) {
                        return ip.to_string();
                    }
                }
            }
            return remote;
        }
        if self.cfg.trust_proxy_headers {
            let xff = r.header("X-Forwarded-For");
            if !xff.is_empty() {
                for part in xff.split(',') {
                    let ip = part.trim();
                    if ip.parse::<IpAddr>().is_ok() {
                        return ip.to_string();
                    }
                }
            }
            let xr = r.header("X-Real-IP").trim();
            if !xr.is_empty() && xr.parse::<IpAddr>().is_ok() {
                return xr.to_string();
            }
        }
        remote
    }

    fn prefix_ip(&self, ip: &str) -> String {
        let Ok(parsed) = ip.parse::<IpAddr>() else { return ip.to_string() };
        match parsed {
            IpAddr::V4(v4) => {
                let bits = self.cfg.client_ip_prefix_v4;
                let mask = if bits == 0 { 0u32 } else { u32::MAX << (32 - bits) };
                let masked = u32::from(v4) & mask;
                format!("{}/{}", std::net::Ipv4Addr::from(masked), bits)
            }
            IpAddr::V6(v6) => {
                if let Some(v4) = v6.to_ipv4_mapped() {
                    let bits = self.cfg.client_ip_prefix_v4;
                    let mask = if bits == 0 { 0u32 } else { u32::MAX << (32 - bits) };
                    let masked = u32::from(v4) & mask;
                    return format!("{}/{}", std::net::Ipv4Addr::from(masked), bits);
                }
                let bits = self.cfg.client_ip_prefix_v6;
                let octets = v6.octets();
                let mut masked = [0u8; 16];
                for i in 0..16 {
                    let bit_lo = i * 8;
                    if bits as usize >= bit_lo + 8 {
                        masked[i] = octets[i];
                    } else if (bits as usize) > bit_lo {
                        let keep = bits as usize - bit_lo;
                        masked[i] = octets[i] & (0xffu8 << (8 - keep));
                    }
                }
                format!("{}/{}", std::net::Ipv6Addr::from(masked), bits)
            }
        }
    }

    fn put_record(&self, key: &str, value: J, ttl: Duration) {
        self.store.set(key, value.dump().into_bytes(), ttl);
    }

    fn take_record(&self, key: &str) -> Option<J> {
        let raw = self.store.take(key)?;
        json::parse(&String::from_utf8_lossy(&raw))
    }

    fn create_challenge(&self, r: &HttpRequest) -> Result<Challenge, String> {
        let (lock, cv) = &*self.gen;
        {
            let mut n = lock.lock().unwrap();
            while *n >= self.cfg.max_concurrent_generations {
                n = cv.wait(n).unwrap();
            }
            *n += 1;
        }
        let result = (|| {
            let seed = self.rnd.lock().unwrap().next_u64();
            let gen = self.cfg.generator.clone().unwrap_or_else(|| Arc::new(image::generate));
            let req = GenRequest {
                width: self.cfg.width,
                height: self.cfg.height,
                piece_size: self.cfg.piece_size,
                decoys: self.cfg.decoys,
            };
            let g = gen(&req, &mut Prng::seeded(seed));
            let bg_uri = jpeg::jpeg_data_uri(&g.background.pix, g.background.w, g.background.h, 82);
            let softened = image::soften_piece(&g.piece, &mut Prng::seeded(seed ^ 0x9e37_79b9));
            let piece_uri = png::png_data_uri(&softened.pix, softened.w, softened.h);
            let id = rand::random_id(16).map_err(|e| e.to_string())?;
            let mut rec = obj(vec![
                ("id", s(&id)),
                ("answerX", J::Num((g.target_x - g.piece_x) as f64)),
                ("width", J::Num(g.background.w as f64)),
                ("height", J::Num(g.background.h as f64)),
                ("pieceX", J::Num(g.piece_x as f64)),
                ("pieceY", J::Num(g.target_y as f64)),
                ("pieceW", J::Num(g.piece_w as f64)),
                ("pieceH", J::Num(g.piece_h as f64)),
                ("clientKey", s(&self.client_key(r))),
                ("createdAt", J::Num(now_ms() as f64)),
                ("attemptsLeft", J::Num(self.cfg.attempts_per_challenge as f64)),
            ]);
            let mut pow = None;
            if self.cfg.pow.enabled {
                let prefix = rand::random_id(8).map_err(|e| e.to_string())?;
                if let J::Obj(items) = &mut rec {
                    items.push(("powPrefix".into(), s(&prefix)));
                }
                pow = Some(PoWQuestion { algo: "sha256".into(), prefix, bits: self.cfg.pow.bits });
            }
            self.put_record(&format!("{}{}", CH_PREFIX, id), rec, self.cfg.challenge_ttl + Duration::from_secs(60));
            self.emit(Event {
                kind: "challenge".into(),
                challenge_id: id.clone(),
                client_key: self.client_key(r),
                reason: String::new(),
                notes: Vec::new(),
                ip: String::new(),
                elapsed: Duration::ZERO,
                at: SystemTime::now(),
            });
            Ok(Challenge {
                id,
                background: bg_uri,
                piece: piece_uri,
                width: g.background.w,
                height: g.background.h,
                piece_x: g.piece_x,
                piece_y: g.target_y,
                piece_width: g.piece_w,
                piece_height: g.piece_h,
                decoys: g.decoys,
                mode: "puzzle".into(),
                tolerance: self.cfg.tolerance,
                expires_in: self.cfg.challenge_ttl.as_secs(),
                pow,
            })
        })();
        {
            let mut n = lock.lock().unwrap();
            *n -= 1;
            cv.notify_one();
        }
        result
    }

    fn new_plain_challenge(&self, parent_client: &str) -> Result<String, String> {
        let id = rand::random_id(16).map_err(|e| e.to_string())?;
        let rec = obj(vec![
            ("id", s(&id)),
            ("stage", s("plain")),
            ("answerX", J::Num(100.0)),
            ("clientKey", s(parent_client)),
            ("createdAt", J::Num(now_ms() as f64)),
            ("attemptsLeft", J::Num(self.cfg.attempts_per_challenge as f64)),
        ]);
        self.put_record(&format!("{}{}", CH_PREFIX, id), rec, self.cfg.challenge_ttl + Duration::from_secs(60));
        self.emit(Event {
            kind: "challenge".into(),
            challenge_id: id.clone(),
            client_key: parent_client.into(),
            reason: String::new(),
            notes: Vec::new(),
            ip: String::new(),
            elapsed: Duration::ZERO,
            at: SystemTime::now(),
        });
        Ok(id)
    }

    fn issue_ticket(&self, ch_id: &str, client_key: &str) -> Result<String, String> {
        let id = rand::random_id(16).map_err(|e| e.to_string())?;
        let now = now_ms();
        let rec = obj(vec![
            ("id", s(&id)),
            ("challengeId", s(ch_id)),
            ("clientKey", s(client_key)),
            ("createdAt", J::Num(now as f64)),
            ("expiresAt", J::Num((now + self.cfg.ticket_ttl.as_millis() as i64) as f64)),
        ]);
        self.put_record(&format!("{}{}", TK_PREFIX, id), rec, self.cfg.ticket_ttl);
        Ok(id)
    }

    /// 消费一次性票据；同一张只能用一次。不检查客户端。
    pub fn consume_ticket(&self, ticket: &str) -> Result<TicketInfo, TicketError> {
        self.consume_ticket_inner(ticket, "")
    }

    /// 消费票据并核对客户端；核对失败也会作废。
    pub fn consume_ticket_for(&self, ticket: &str, r: &HttpRequest) -> Result<TicketInfo, TicketError> {
        self.consume_ticket_inner(ticket, &self.client_key(r))
    }

    fn consume_ticket_inner(&self, ticket: &str, client_key: &str) -> Result<TicketInfo, TicketError> {
        if ticket.is_empty() {
            return Err(TicketError::Invalid);
        }
        let rec = self.take_record(&format!("{}{}", TK_PREFIX, ticket)).ok_or(TicketError::Invalid)?;
        let rec_client = rec.str_or("clientKey", "");
        if self.cfg.bind_to_client && !client_key.is_empty() && rec_client != client_key {
            return Err(TicketError::Invalid);
        }
        let expires = rec.get("expiresAt").and_then(|v| v.as_i64()).unwrap_or(0);
        if now_ms() > expires {
            return Err(TicketError::Expired);
        }
        Ok(TicketInfo {
            id: rec.str_or("id", ""),
            challenge_id: rec.str_or("challengeId", ""),
            client_key: rec_client,
            created_at: ms_to_time(rec.get("createdAt").and_then(|v| v.as_i64()).unwrap_or(0)),
            expires_at: ms_to_time(expires),
        })
    }

    /// 路由入口：Prefix 下的 challenge 与 verify，含 CORS 与安全响应头。
    pub fn handle(&self, r: &HttpRequest) -> HttpResponse {
        let base = self.cfg.prefix.trim_end_matches('/').to_string();
        let resp_headers = vec![
            ("Cache-Control".into(), "no-store, no-cache, must-revalidate, private".into()),
            ("X-Content-Type-Options".into(), "nosniff".into()),
            ("Referrer-Policy".into(), "no-referrer".into()),
        ];
        let mut cors_headers: Vec<(String, String)> = Vec::new();
        if let Some(cors) = self.apply_cors(r) {
            if cors.status == 204 {
                let mut resp = cors;
                resp.headers.extend(resp_headers);
                return resp;
            }
            cors_headers = cors.headers;
        }
        let path = r.path.as_str();
        let mut resp = if path == format!("{}/challenge", base) {
            self.handle_challenge(r)
        } else if path == format!("{}/verify", base) {
            self.handle_verify(r)
        } else {
            HttpResponse::json(404, obj(vec![("error", s("not_found"))]))
        };
        resp.headers.extend(cors_headers);
        resp.headers.extend(resp_headers);
        resp
    }

    fn handle_challenge(&self, r: &HttpRequest) -> HttpResponse {
        if r.method == "HEAD" {
            return HttpResponse {
                status: 200,
                headers: vec![("Content-Type".into(), "application/json; charset=utf-8".into())],
                body: Vec::new(),
            };
        }
        if r.method != "GET" {
            return HttpResponse::json(405, obj(vec![("error", s("method_not_allowed"))]));
        }
        if !self.rl.allow(&format!("ch:{}", self.ip_key(r))) {
            self.emit(Event {
                kind: "rate_limited".into(),
                challenge_id: String::new(),
                client_key: self.client_key(r),
                reason: String::new(),
                notes: Vec::new(),
                ip: self.client_ip(r),
                elapsed: Duration::ZERO,
                at: SystemTime::now(),
            });
            return HttpResponse::json(429, obj(vec![("error", s(CODE_RATE_LIMITED))]));
        }
        match self.create_challenge(r) {
            Ok(ch) => HttpResponse::json(200, ch.to_json()),
            Err(e) => {
                self.log_err(&format!("generate challenge failed: {}", e));
                HttpResponse::json(500, obj(vec![("error", s("internal"))]))
            }
        }
    }

    fn handle_verify(&self, r: &HttpRequest) -> HttpResponse {
        if r.method != "POST" {
            return HttpResponse::json(405, obj(vec![("error", s("method_not_allowed"))]));
        }
        if !self.rl.allow(&format!("vf:{}", self.ip_key(r))) {
            self.emit(Event {
                kind: "rate_limited".into(),
                challenge_id: String::new(),
                client_key: self.client_key(r),
                reason: String::new(),
                notes: Vec::new(),
                ip: self.client_ip(r),
                elapsed: Duration::ZERO,
                at: SystemTime::now(),
            });
            return HttpResponse::json(429, obj(vec![("error", s(CODE_RATE_LIMITED))]));
        }
        if r.body.len() > self.cfg.max_body_bytes {
            return HttpResponse::json(400, obj(vec![("error", s(CODE_BAD_REQUEST))]));
        }
        let text = String::from_utf8_lossy(&r.body);
        let Some(v) = json::parse(&text) else {
            return HttpResponse::json(400, obj(vec![("error", s(CODE_BAD_REQUEST))]));
        };
        let req = VerifyRequest::from_json(&v);
        let mut res = self.verify(r, &req);
        if self.cfg.debug && !res.ok {
            res.reason = res.code.clone();
        }
        if !res.ok {
            res.retry = true;
        }
        HttpResponse::json(200, res.to_json())
    }

    fn apply_cors(&self, r: &HttpRequest) -> Option<HttpResponse> {
        if self.cfg.allow_origins.is_empty() {
            return None;
        }
        let origin = r.header("Origin");
        if origin.is_empty() {
            return None;
        }
        let allowed = self
            .cfg
            .allow_origins
            .iter()
            .find(|o| *o == "*" || o.eq_ignore_ascii_case(origin))?;
        let mut headers = Vec::new();
        if allowed == "*" {
            headers.push(("Access-Control-Allow-Origin".into(), "*".into()));
        } else {
            headers.push(("Access-Control-Allow-Origin".into(), origin.to_string()));
            headers.push(("Access-Control-Allow-Credentials".into(), "true".into()));
            headers.push(("Vary".into(), "Origin".into()));
        }
        headers.push(("Access-Control-Allow-Methods".into(), "GET, POST, OPTIONS".into()));
        let allow_headers = if self.cfg.allow_headers.is_empty() {
            "Content-Type, X-Captcha-Client, Authorization".to_string()
        } else {
            self.cfg.allow_headers.join(", ")
        };
        headers.push(("Access-Control-Allow-Headers".into(), allow_headers));
        headers.push(("Access-Control-Max-Age".into(), "600".into()));
        if r.method == "OPTIONS" {
            return Some(HttpResponse { status: 204, headers, body: Vec::new() });
        }
        // 非预检：头随正常响应一起返回，这里借道空响应合并。
        Some(HttpResponse { status: 0, headers, body: Vec::new() })
    }
}

fn parse_cidr(cidr: &str) -> Option<(IpAddr, u8)> {
    let (ip, bits) = cidr.split_once('/')?;
    let ip: IpAddr = ip.trim().parse().ok()?;
    let bits: u8 = bits.trim().parse().ok()?;
    let max = if ip.is_ipv4() { 32 } else { 128 };
    if bits > max {
        return None;
    }
    Some((ip, bits))
}

fn ip_in_nets(ip: &str, nets: &[(IpAddr, u8)]) -> bool {
    let Ok(addr) = ip.parse::<IpAddr>() else { return false };
    nets.iter().any(|(net, bits)| match (addr, net) {
        (IpAddr::V4(a), IpAddr::V4(n)) => {
            let mask = if *bits == 0 { 0u32 } else { u32::MAX << (32 - bits) };
            (u32::from(a) & mask) == (u32::from(*n) & mask)
        }
        (IpAddr::V6(a), IpAddr::V6(n)) => {
            let (ao, no) = (a.octets(), n.octets());
            (0..16).all(|i| {
                let bit_lo = i * 8;
                if *bits as usize >= bit_lo + 8 {
                    ao[i] == no[i]
                } else if (*bits as usize) > bit_lo {
                    let keep = *bits as usize - bit_lo;
                    let m = 0xffu8 << (8 - keep);
                    (ao[i] & m) == (no[i] & m)
                } else {
                    true
                }
            })
        }
        _ => false,
    })
}