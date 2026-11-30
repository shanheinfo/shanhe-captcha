//! 校验主流程：取挑战 → 客户端绑定 → 时效 → PoW → 轨迹 → 容差 → 行为 → 第二道/票据。

use std::time::{Duration, SystemTime};

use crate::json::{obj, s, J};
use crate::types::*;
use crate::{Captcha, HttpRequest, CH_PREFIX};

struct Record {
    id: String,
    stage: String,
    answer_x: f64,
    client_key: String,
    created_at: i64,
    attempts_left: i64,
    pow_prefix: String,
}

impl Record {
    fn from_json(v: &J) -> Record {
        Record {
            id: v.str_or("id", ""),
            stage: v.str_or("stage", ""),
            answer_x: v.num_or("answerX", 0.0),
            client_key: v.str_or("clientKey", ""),
            created_at: v.get("createdAt").and_then(|x| x.as_i64()).unwrap_or(0),
            attempts_left: v.get("attemptsLeft").and_then(|x| x.as_i64()).unwrap_or(0),
            pow_prefix: v.str_or("powPrefix", ""),
        }
    }

    fn to_json(&self) -> J {
        let mut items = vec![
            ("id", s(&self.id)),
            ("answerX", J::Num(self.answer_x)),
            ("clientKey", s(&self.client_key)),
            ("createdAt", J::Num(self.created_at as f64)),
            ("attemptsLeft", J::Num(self.attempts_left as f64)),
        ];
        if !self.stage.is_empty() {
            items.push(("stage", s(&self.stage)));
        }
        if !self.pow_prefix.is_empty() {
            items.push(("powPrefix", s(&self.pow_prefix)));
        }
        obj(items)
    }
}

impl Captcha {
    pub(crate) fn verify(&self, r: &HttpRequest, req: &VerifyRequest) -> VerifyResult {
        if req.id.is_empty() {
            return VerifyResult::fail(CODE_BAD_REQUEST);
        }
        let key = format!("{}{}", CH_PREFIX, req.id);
        let Some(raw) = self.take_record(&key) else {
            return VerifyResult::fail(CODE_INVALID);
        };
        let mut rec = Record::from_json(&raw);

        if self.cfg.bind_to_client && rec.client_key != self.client_key(r) {
            self.emit(Event {
                kind: "failure".into(),
                challenge_id: rec.id.clone(),
                client_key: rec.client_key.clone(),
                reason: CODE_CLIENT_MISMATCH.into(),
                notes: Vec::new(),
                ip: String::new(),
                elapsed: Duration::ZERO,
                at: SystemTime::now(),
            });
            return VerifyResult::fail(CODE_CLIENT_MISMATCH);
        }

        let now = now_ms();
        let elapsed_ms = now - rec.created_at;
        let elapsed = Duration::from_millis(elapsed_ms.max(0) as u64);
        if elapsed > self.cfg.challenge_ttl {
            return VerifyResult::fail(CODE_EXPIRED);
        }
        if elapsed < self.cfg.min_solve_duration {
            self.penalize(&key, &mut rec);
            self.emit(Event {
                kind: "failure".into(),
                challenge_id: rec.id.clone(),
                client_key: rec.client_key.clone(),
                reason: CODE_TOO_FAST.into(),
                notes: Vec::new(),
                ip: String::new(),
                elapsed,
                at: SystemTime::now(),
            });
            return VerifyResult::fail(CODE_TOO_FAST);
        }

        if self.cfg.pow.enabled && rec.stage != "plain" {
            if rec.pow_prefix.is_empty() || !verify_pow(&rec.pow_prefix, self.cfg.pow.bits, &req.nonce) {
                self.penalize(&key, &mut rec);
                return VerifyResult::fail(CODE_POW);
            }
        }

        if self.cfg.verify_trail && !self.check_trail(&req.trail, req.x) {
            self.penalize(&key, &mut rec);
            self.emit(Event {
                kind: "failure".into(),
                challenge_id: rec.id.clone(),
                client_key: rec.client_key.clone(),
                reason: CODE_TRAIL.into(),
                notes: Vec::new(),
                ip: String::new(),
                elapsed,
                at: SystemTime::now(),
            });
            return VerifyResult::fail(CODE_TRAIL);
        }

        if (req.x - rec.answer_x).abs() > self.cfg.tolerance as f64 {
            self.penalize(&key, &mut rec);
            self.emit(Event {
                kind: "failure".into(),
                challenge_id: rec.id.clone(),
                client_key: rec.client_key.clone(),
                reason: CODE_MISMATCH.into(),
                notes: Vec::new(),
                ip: String::new(),
                elapsed,
                at: SystemTime::now(),
            });
            return VerifyResult::fail(CODE_MISMATCH);
        }

        let mut score = 100;
        if self.cfg.behavior.enabled {
            let (sc, notes) = crate::behavior::score_behavior(&self.cfg.behavior, &req.trail, req.behavior.as_ref());
            score = sc;
            if sc < self.cfg.behavior.min_score {
                self.penalize(&key, &mut rec);
                self.emit(Event {
                    kind: "failure".into(),
                    challenge_id: rec.id.clone(),
                    client_key: rec.client_key.clone(),
                    reason: CODE_BEHAVIOR.into(),
                    notes,
                    ip: String::new(),
                    elapsed,
                    at: SystemTime::now(),
                });
                let mut res = VerifyResult::fail(CODE_BEHAVIOR);
                res.score = Some(sc);
                return res;
            }
        }

        if self.cfg.second_gate.enabled && rec.stage != "plain" {
            match self.new_plain_challenge(&rec.client_key) {
                Ok(plain_id) => {
                    let mut res = VerifyResult { ok: true, next: "plain".into(), next_id: plain_id, ..Default::default() };
                    res.score = Some(score);
                    return res;
                }
                Err(e) => {
                    self.log_err(&format!("create second gate failed: {}", e));
                    let mut res = VerifyResult::fail(CODE_INVALID);
                    res.score = Some(score);
                    return res;
                }
            }
        }

        match self.issue_ticket(&rec.id, &rec.client_key) {
            Ok(ticket) => {
                self.emit(Event {
                    kind: "success".into(),
                    challenge_id: rec.id.clone(),
                    client_key: rec.client_key.clone(),
                    reason: String::new(),
                    notes: Vec::new(),
                    ip: String::new(),
                    elapsed,
                    at: SystemTime::now(),
                });
                let mut res = VerifyResult { ok: true, ticket, ..Default::default() };
                res.score = Some(score);
                res
            }
            Err(e) => {
                self.log_err(&format!("issue ticket failed: {}", e));
                VerifyResult::fail(CODE_INVALID)
            }
        }
    }

    fn penalize(&self, key: &str, rec: &mut Record) {
        rec.attempts_left -= 1;
        if rec.attempts_left > 0 {
            let remaining = rec.created_at + self.cfg.challenge_ttl.as_millis() as i64 - now_ms();
            if remaining > 0 {
                self.put_record(key, rec.to_json(), Duration::from_millis(remaining as u64));
                return;
            }
        }
        self.store.delete(key);
    }

    fn check_trail(&self, trail: &[TrailPoint], final_x: f64) -> bool {
        if trail.len() < self.cfg.min_trail_points || trail.len() > self.cfg.max_trail_points {
            return false;
        }
        if trail[0].t < 0 || trail[0].x.abs() > 6.0 || trail[0].y.abs() > 6.0 {
            return false;
        }
        let mut prev = trail[0];
        for p in &trail[1..] {
            let mut dt = (p.t - prev.t) as f64;
            if dt < 0.0 {
                return false;
            }
            if dt < 1.0 {
                dt = 1.0;
            }
            let d = ((p.x - prev.x).powi(2) + (p.y - prev.y).powi(2)).sqrt();
            if d / dt > self.cfg.max_speed_px_per_ms {
                return false;
            }
            prev = *p;
        }
        let last = trail[trail.len() - 1];
        if (last.x - final_x).abs() > 3.0 || last.x.abs() < 1.0 {
            return false;
        }
        if last.t > self.cfg.challenge_ttl.as_millis() as i64 {
            return false;
        }
        true
    }
}

pub(crate) fn verify_pow(prefix: &str, bits: u32, nonce: &str) -> bool {
    if bits == 0 {
        return true;
    }
    if nonce.len() > 64 {
        return false;
    }
    let sum = crate::sha256::sha256(format!("{}{}", prefix, nonce).as_bytes());
    crate::sha256::leading_zero_bits(&sum) >= bits
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pow_roundtrip() {
        let prefix = "abcd1234";
        let bits = 10;
        let mut nonce = 0u64;
        loop {
            let n = nonce.to_string();
            if verify_pow(prefix, bits, &n) {
                assert!(verify_pow(prefix, bits, &n));
                assert!(!verify_pow(prefix, bits + 6, &n) || crate::sha256::leading_zero_bits(&crate::sha256::sha256(format!("{}{}", prefix, n).as_bytes())) >= bits + 6);
                break;
            }
            nonce += 1;
            assert!(nonce < 200_000);
        }
        assert!(!verify_pow(prefix, bits, ""));
    }
}