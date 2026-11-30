//! 协议类型：与前端组件和 Go 版共用同一套 JSON 字段。

use std::time::{Duration, SystemTime};

use crate::json::{obj, s, J};

pub const CODE_INVALID: &str = "invalid";
pub const CODE_EXPIRED: &str = "expired";
pub const CODE_MISMATCH: &str = "mismatch";
pub const CODE_TOO_FAST: &str = "too_fast";
pub const CODE_TRAIL: &str = "trail";
pub const CODE_BEHAVIOR: &str = "behavior";
pub const CODE_POW: &str = "pow";
pub const CODE_CLIENT_MISMATCH: &str = "client_mismatch";
pub const CODE_RATE_LIMITED: &str = "rate_limited";
pub const CODE_BAD_REQUEST: &str = "bad_request";

/// 轨迹点。t 毫秒，x/y 相对拖动起点的图片像素。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TrailPoint {
    pub t: i64,
    pub x: f64,
    pub y: f64,
    pub p: f64,
}

/// 前端上报的拖动信号。
#[derive(Clone, Debug, Default)]
pub struct BehaviorSignals {
    pub pointer_type: String,
    pub events: i64,
    pub trusted: i64,
    pub coalesced: i64,
    pub keyboard: bool,
}

#[derive(Clone, Debug)]
pub struct PoWQuestion {
    pub algo: String,
    pub prefix: String,
    pub bits: u32,
}

/// 发给前端的挑战，不含缺口答案。
#[derive(Clone, Debug)]
pub struct Challenge {
    pub id: String,
    pub background: String,
    pub piece: String,
    pub width: usize,
    pub height: usize,
    pub piece_x: i64,
    pub piece_y: i64,
    pub piece_width: usize,
    pub piece_height: usize,
    pub decoys: usize,
    pub mode: String,
    pub tolerance: i64,
    pub expires_in: u64,
    pub pow: Option<PoWQuestion>,
}

impl Challenge {
    pub fn to_json(&self) -> J {
        let mut items = vec![
            ("id", s(&self.id)),
            ("background", s(&self.background)),
            ("piece", s(&self.piece)),
            ("width", J::Num(self.width as f64)),
            ("height", J::Num(self.height as f64)),
            ("pieceX", J::Num(self.piece_x as f64)),
            ("pieceY", J::Num(self.piece_y as f64)),
            ("pieceWidth", J::Num(self.piece_width as f64)),
            ("pieceHeight", J::Num(self.piece_height as f64)),
            ("mode", s(&self.mode)),
            ("tolerance", J::Num(self.tolerance as f64)),
            ("expiresIn", J::Num(self.expires_in as f64)),
        ];
        if self.decoys > 0 {
            items.push(("decoys", J::Num(self.decoys as f64)));
        }
        if let Some(p) = &self.pow {
            items.push((
                "pow",
                obj(vec![("algo", s(&p.algo)), ("prefix", s(&p.prefix)), ("bits", J::Num(p.bits as f64))]),
            ));
        }
        obj(items)
    }
}

#[derive(Clone, Debug, Default)]
pub struct VerifyRequest {
    pub id: String,
    pub x: f64,
    pub y: f64,
    pub trail: Vec<TrailPoint>,
    pub nonce: String,
    pub behavior: Option<BehaviorSignals>,
}

impl VerifyRequest {
    pub fn from_json(v: &J) -> VerifyRequest {
        let mut req = VerifyRequest {
            id: v.str_or("id", ""),
            x: v.num_or("x", 0.0),
            y: v.num_or("y", 0.0),
            nonce: v.str_or("nonce", ""),
            ..Default::default()
        };
        if let Some(arr) = v.get("trail").and_then(|t| t.as_arr()) {
            for p in arr {
                req.trail.push(TrailPoint {
                    t: p.get("t").and_then(|x| x.as_i64()).unwrap_or(0),
                    x: p.num_or("x", 0.0),
                    y: p.num_or("y", 0.0),
                    p: p.num_or("p", 0.0),
                });
            }
        }
        if let Some(b) = v.get("behavior") {
            if matches!(b, J::Obj(_)) {
                req.behavior = Some(BehaviorSignals {
                    pointer_type: b.str_or("pointerType", ""),
                    events: b.get("events").and_then(|x| x.as_i64()).unwrap_or(0),
                    trusted: b.get("trusted").and_then(|x| x.as_i64()).unwrap_or(0),
                    coalesced: b.get("coalesced").and_then(|x| x.as_i64()).unwrap_or(0),
                    keyboard: b.get("keyboard").and_then(|x| x.as_bool()).unwrap_or(false),
                });
            }
        }
        req
    }
}

#[derive(Clone, Debug, Default)]
pub struct VerifyResult {
    pub ok: bool,
    pub ticket: String,
    pub code: String,
    pub reason: String,
    pub retry: bool,
    pub score: Option<i32>,
    pub next: String,
    pub next_id: String,
}

impl VerifyResult {
    pub fn fail(code: &str) -> VerifyResult {
        VerifyResult { ok: false, code: code.into(), ..Default::default() }
    }

    pub fn to_json(&self) -> J {
        let mut items = vec![("ok", J::Bool(self.ok)), ("retry", J::Bool(self.retry))];
        if !self.ticket.is_empty() {
            items.push(("ticket", s(&self.ticket)));
        }
        if !self.code.is_empty() {
            items.push(("code", s(&self.code)));
        }
        if !self.reason.is_empty() {
            items.push(("reason", s(&self.reason)));
        }
        if let Some(sc) = self.score {
            if sc != 0 {
                items.push(("score", J::Num(sc as f64)));
            }
        }
        if !self.next.is_empty() {
            items.push(("next", s(&self.next)));
        }
        if !self.next_id.is_empty() {
            items.push(("nextId", s(&self.next_id)));
        }
        obj(items)
    }
}

#[derive(Clone, Debug)]
pub struct TicketInfo {
    pub id: String,
    pub challenge_id: String,
    pub client_key: String,
    pub created_at: SystemTime,
    pub expires_at: SystemTime,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TicketError {
    Invalid,
    Expired,
}

/// 运行事件：challenge / success / failure / rate_limited。
#[derive(Clone, Debug)]
pub struct Event {
    pub kind: String,
    pub challenge_id: String,
    pub client_key: String,
    pub reason: String,
    pub notes: Vec<String>,
    pub ip: String,
    pub elapsed: Duration,
    pub at: SystemTime,
}

pub(crate) fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub(crate) fn ms_to_time(ms: i64) -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_millis(ms.max(0) as u64)
}