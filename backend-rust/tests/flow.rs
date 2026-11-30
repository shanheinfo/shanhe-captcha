//! 全流程与安全用例：挑战 → PoW → 轨迹 → 第二道 → 票据 → 重放拒绝。

use std::sync::Arc;
use std::time::Duration;

use shanhe_captcha::json::{self, obj, s, J};
use shanhe_captcha::{Captcha, Config, HttpRequest, RateLimitConfig, TrailPoint};

fn captcha() -> Arc<Captcha> {
    let mut cfg = Config::default();
    cfg.pow.bits = 8;
    cfg.second_gate.enabled = true;
    cfg.rate_limit = RateLimitConfig { enabled: true, burst: 50, refill_per_second: 10.0, max_keys: 1000 };
    Arc::new(Captcha::new(cfg).unwrap())
}

fn req(method: &str, path: &str, body: Option<J>, client: &str) -> HttpRequest {
    HttpRequest {
        method: method.into(),
        path: path.into(),
        headers: vec![
            ("User-Agent".into(), "flow-test".into()),
            ("X-Captcha-Client".into(), client.into()),
            ("Content-Type".into(), "application/json".into()),
        ],
        remote_addr: "127.0.0.1".into(),
        body: body.map(|v| v.dump().into_bytes()).unwrap_or_default(),
    }
}

fn get_challenge(c: &Captcha, client: &str) -> J {
    let resp = c.handle(&req("GET", "/captcha/challenge", None, client));
    assert_eq!(resp.status, 200);
    json::parse(&String::from_utf8_lossy(&resp.body)).unwrap()
}

fn solve_pow(ch: &J) -> String {
    let pow = ch.get("pow").unwrap();
    let prefix = pow.str_or("prefix", "");
    let bits = pow.get("bits").unwrap().as_i64().unwrap() as u32;
    let mut n = 0u64;
    loop {
        let nonce = n.to_string();
        let sum = shanhe_captcha::sha256::sha256(format!("{}{}", prefix, nonce).as_bytes());
        if shanhe_captcha::sha256::leading_zero_bits(&sum) >= bits {
            return nonce;
        }
        n += 1;
        assert!(n < 1_000_000);
    }
}

fn answer_of(c: &Captcha, id: &str) -> f64 {
    let raw = c.store().get(&format!("sc:ch:{}", id)).unwrap();
    let rec = json::parse(&String::from_utf8_lossy(&raw)).unwrap();
    rec.num_or("answerX", 0.0)
}

fn human_trail(end_x: f64) -> Vec<TrailPoint> {
    let mut pts = Vec::new();
    let mut t = 0i64;
    let n = 40;
    for i in 0..n {
        let p = i as f64 / (n - 1) as f64;
        let ease = p * p * (3.0 - 2.0 * p);
        let x = end_x * ease + if i == n - 2 { 3.0 } else { 0.0 };
        let y = (i as f64 * 0.7).sin() * 1.4;
        pts.push(TrailPoint { t, x, y, p: 0.5 });
        t += 14 + (i % 5) as i64 * 6 + if i == 20 { 150 } else { 0 };
    }
    pts.last_mut().unwrap().x = end_x;
    pts
}

fn trail_json(trail: &[TrailPoint]) -> J {
    J::Arr(
        trail
            .iter()
            .map(|p| obj(vec![("t", J::Num(p.t as f64)), ("x", J::Num(p.x)), ("y", J::Num(p.y)), ("p", J::Num(p.p))]))
            .collect(),
    )
}

fn behavior_json(n: usize) -> J {
    obj(vec![
        ("pointerType", s("mouse")),
        ("events", J::Num(n as f64)),
        ("trusted", J::Num(n as f64)),
        ("coalesced", J::Num((n + 8) as f64)),
    ])
}

fn verify_body(id: &str, x: f64, trail: &[TrailPoint], nonce: &str) -> J {
    obj(vec![
        ("id", s(id)),
        ("x", J::Num(x)),
        ("trail", trail_json(trail)),
        ("nonce", s(nonce)),
        ("behavior", behavior_json(trail.len())),
    ])
}

fn post_verify(c: &Captcha, body: J, client: &str) -> J {
    let resp = c.handle(&req("POST", "/captcha/verify", Some(body), client));
    assert_eq!(resp.status, 200);
    json::parse(&String::from_utf8_lossy(&resp.body)).unwrap()
}

#[test]
fn full_flow_with_second_gate_and_ticket_replay() {
    let c = captcha();
    let ch = get_challenge(&c, "dev-a");
    let id = ch.str_or("id", "");
    assert_eq!(ch.str_or("mode", ""), "puzzle");
    assert!(ch.str_or("background", "").starts_with("data:image/jpeg;base64,"));
    assert!(ch.str_or("piece", "").starts_with("data:image/png;base64,"));
    let nonce = solve_pow(&ch);
    let answer = answer_of(&c, &id);
    std::thread::sleep(Duration::from_millis(300));
    let trail = human_trail(answer);
    let res = post_verify(&c, verify_body(&id, answer, &trail, &nonce), "dev-a");
    assert_eq!(res.get("ok").and_then(|v| v.as_bool()), Some(true), "{:?}", res);
    assert_eq!(res.str_or("next", ""), "plain");
    let plain_id = res.str_or("nextId", "");

    // 同一张拼图再提交：已取走，invalid。
    let replay = post_verify(&c, verify_body(&id, answer, &trail, &nonce), "dev-a");
    assert_eq!(replay.str_or("code", ""), "invalid");

    std::thread::sleep(Duration::from_millis(300));
    let trail2 = human_trail(100.0);
    let res2 = post_verify(&c, verify_body(&plain_id, 100.0, &trail2, ""), "dev-a");
    assert_eq!(res2.get("ok").and_then(|v| v.as_bool()), Some(true), "{:?}", res2);
    let ticket = res2.str_or("ticket", "");
    assert!(!ticket.is_empty());

    let login_req = req("POST", "/api/login", None, "dev-a");
    let info = c.consume_ticket_for(&ticket, &login_req).unwrap();
    assert_eq!(info.challenge_id, plain_id);
    assert!(c.consume_ticket_for(&ticket, &login_req).is_err());
    // 换客户端消费同一张票：作废。用不开第二道的实例拿票。
    let mut cfg2 = Config::default();
    cfg2.pow.bits = 8;
    cfg2.rate_limit = RateLimitConfig { enabled: true, burst: 50, refill_per_second: 10.0, max_keys: 1000 };
    let c2 = Captcha::new(cfg2).unwrap();
    let ch2 = get_challenge(&c2, "dev-b");
    let id2 = ch2.str_or("id", "");
    let nonce2 = solve_pow(&ch2);
    let answer2 = answer_of(&c2, &id2);
    std::thread::sleep(Duration::from_millis(300));
    let res3 = post_verify(&c2, verify_body(&id2, answer2, &human_trail(answer2), &nonce2), "dev-b");
    let ticket2 = res3.str_or("ticket", "");
    assert!(!ticket2.is_empty());
    let other = req("POST", "/api/login", None, "dev-c");
    assert!(c2.consume_ticket_for(&ticket2, &other).is_err());
    assert!(c2.consume_ticket(&ticket2).is_err());
    c2.close();
    c.close();
}

#[test]
fn failure_codes() {
    let c = captcha();
    // 太快。
    let ch = get_challenge(&c, "d");
    let id = ch.str_or("id", "");
    let nonce = solve_pow(&ch);
    let answer = answer_of(&c, &id);
    let res = post_verify(&c, verify_body(&id, answer, &human_trail(answer), &nonce), "d");
    assert_eq!(res.str_or("code", ""), "too_fast");

    // 客户端不一致。
    let ch = get_challenge(&c, "d");
    let id = ch.str_or("id", "");
    let nonce = solve_pow(&ch);
    let answer = answer_of(&c, &id);
    std::thread::sleep(Duration::from_millis(300));
    let res = post_verify(&c, verify_body(&id, answer, &human_trail(answer), &nonce), "other");
    assert_eq!(res.str_or("code", ""), "client_mismatch");

    // PoW 错。
    let ch = get_challenge(&c, "d");
    let id = ch.str_or("id", "");
    let answer = answer_of(&c, &id);
    std::thread::sleep(Duration::from_millis(300));
    let res = post_verify(&c, verify_body(&id, answer, &human_trail(answer), "0"), "d");
    assert_eq!(res.str_or("code", ""), "pow");

    // 轨迹点太少。
    let ch = get_challenge(&c, "d");
    let id = ch.str_or("id", "");
    let nonce = solve_pow(&ch);
    let answer = answer_of(&c, &id);
    std::thread::sleep(Duration::from_millis(300));
    let short = human_trail(answer)[..3].to_vec();
    let res = post_verify(&c, verify_body(&id, answer, &short, &nonce), "d");
    assert_eq!(res.str_or("code", ""), "trail");

    // 位置错。
    let ch = get_challenge(&c, "d");
    let id = ch.str_or("id", "");
    let nonce = solve_pow(&ch);
    let answer = answer_of(&c, &id);
    std::thread::sleep(Duration::from_millis(300));
    let wrong = answer + 60.0;
    let res = post_verify(&c, verify_body(&id, wrong, &human_trail(wrong), &nonce), "d");
    assert_eq!(res.str_or("code", ""), "mismatch");

    // 机器人轨迹：匀速直线。
    let ch = get_challenge(&c, "d");
    let id = ch.str_or("id", "");
    let nonce = solve_pow(&ch);
    let answer = answer_of(&c, &id);
    std::thread::sleep(Duration::from_millis(300));
    let robot: Vec<TrailPoint> = (0..30)
        .map(|i| TrailPoint { t: i * 6, x: answer * i as f64 / 29.0, y: 0.0, p: 0.0 })
        .collect();
    let res = post_verify(&c, verify_body(&id, answer, &robot, &nonce), "d");
    assert_eq!(res.str_or("code", ""), "behavior");
    c.close();
}

#[test]
fn http_layer_guards() {
    let mut cfg = Config::default();
    cfg.pow.bits = 8;
    cfg.allow_origins = vec!["*".into()];
    cfg.max_body_bytes = 32;
    cfg.rate_limit = RateLimitConfig { enabled: true, burst: 2, refill_per_second: 0.0, max_keys: 100 };
    let c = Captcha::new(cfg).unwrap();

    // 预检。
    let mut pre = req("OPTIONS", "/captcha/challenge", None, "d");
    pre.headers.push(("Origin".into(), "https://example.com".into()));
    let resp = c.handle(&pre);
    assert_eq!(resp.status, 204);
    assert!(resp.headers.iter().any(|(k, v)| k == "Access-Control-Allow-Origin" && v == "*"));

    // 正常响应带 CORS 与安全头。
    let mut get = req("GET", "/captcha/challenge", None, "d");
    get.headers.push(("Origin".into(), "https://example.com".into()));
    let resp = c.handle(&get);
    assert_eq!(resp.status, 200);
    assert!(resp.headers.iter().any(|(k, _)| k == "Access-Control-Allow-Origin"));
    assert!(resp.headers.iter().any(|(k, _)| k == "X-Content-Type-Options"));

    // 限流：burst 2 之后 429。
    let resp = c.handle(&req("GET", "/captcha/challenge", None, "d"));
    assert_eq!(resp.status, 200);
    let resp = c.handle(&req("GET", "/captcha/challenge", None, "d"));
    assert_eq!(resp.status, 429);

    // 方法不允许。
    let resp = c.handle(&req("POST", "/captcha/challenge", None, "d"));
    assert_eq!(resp.status, 405);

    //  body 超限与坏 JSON。
    let big = obj(vec![("id", s(&"x".repeat(64)))]);
    let resp = c.handle(&req("POST", "/captcha/verify", Some(big), "d"));
    assert_eq!(resp.status, 400);
    let mut bad = req("POST", "/captcha/verify", None, "d");
    bad.body = b"{\"id\":1} trailing".to_vec();
    let resp = c.handle(&bad);
    assert_eq!(resp.status, 400);

    // 未知路径。
    let resp = c.handle(&req("GET", "/captcha/nope", None, "d"));
    assert_eq!(resp.status, 404);
    c.close();
}

#[test]
fn png_payload_decodes() {
    let c = captcha();
    let ch = get_challenge(&c, "d");
    let uri = ch.str_or("piece", "");
    let b64 = uri.strip_prefix("data:image/png;base64,").unwrap();
    let bytes = base64_decode(b64);
    assert_eq!(&bytes[..8], &[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]);
    std::fs::write("/tmp/shc-rust-piece.png", &bytes).unwrap();
    let bg = ch.str_or("background", "");
    let bg_bytes = base64_decode(bg.strip_prefix("data:image/jpeg;base64,").unwrap());
    assert_eq!(&bg_bytes[..2], &[0xff, 0xd8]);
    std::fs::write("/tmp/shc-rust-background.jpg", &bg_bytes).unwrap();
    // 背景 JPEG 应明显小于同尺寸 PNG。
    assert!(bg_bytes.len() < 60_000, "background too big: {}", bg_bytes.len());
    c.close();
}

fn base64_decode(s: &str) -> Vec<u8> {
    let table = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut rev = [255u8; 256];
    for (i, b) in table.iter().enumerate() {
        rev[*b as usize] = i as u8;
    }
    let mut out = Vec::new();
    let mut acc = 0u32;
    let mut n = 0;
    for ch in s.bytes() {
        if ch == b'=' {
            break;
        }
        let v = rev[ch as usize];
        assert_ne!(v, 255);
        acc = (acc << 6) | v as u32;
        n += 6;
        if n >= 8 {
            n -= 8;
            out.push((acc >> n) as u8);
        }
    }
    out
}