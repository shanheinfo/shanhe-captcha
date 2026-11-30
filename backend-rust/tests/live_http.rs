//! 走真实 TCP HTTP 层的全流程：http::serve + 裸 socket 客户端。

use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::Arc;
use std::time::Duration;

use shanhe_captcha::json::{self, obj, s, J};
use shanhe_captcha::{Captcha, Config, RateLimitConfig, TrailPoint};

fn http(addr: &str, method: &str, path: &str, body: Option<&str>, client: &str) -> (u16, J) {
    let mut stream = TcpStream::connect(addr).unwrap();
    stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let body = body.unwrap_or("");
    let req = format!(
        "{} {} HTTP/1.1\r\nHost: {}\r\nUser-Agent: live-test\r\nX-Captcha-Client: {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        method, path, addr, client, body.len(), body
    );
    stream.write_all(req.as_bytes()).unwrap();
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).unwrap();
    let text = String::from_utf8_lossy(&raw);
    let (head, body) = text.split_once("\r\n\r\n").unwrap();
    let status: u16 = head.split_whitespace().nth(1).unwrap().parse().unwrap();
    (status, json::parse(body).unwrap())
}

fn trail(end: f64) -> Vec<TrailPoint> {
    let mut pts = Vec::new();
    let mut t = 0i64;
    let n = 40;
    for i in 0..n {
        let p = i as f64 / (n - 1) as f64;
        let ease = p * p * (3.0 - 2.0 * p);
        let x = end * ease + if i == n - 2 { 3.0 } else { 0.0 };
        let y = (i as f64 * 0.7).sin() * 1.4;
        pts.push(TrailPoint { t, x, y, p: 0.5 });
        t += 14 + (i % 5) as i64 * 6 + if i == 20 { 150 } else { 0 };
    }
    pts.last_mut().unwrap().x = end;
    pts
}

fn trail_json(tr: &[TrailPoint]) -> J {
    J::Arr(
        tr.iter()
            .map(|p| obj(vec![("t", J::Num(p.t as f64)), ("x", J::Num(p.x)), ("y", J::Num(p.y)), ("p", J::Num(p.p))]))
            .collect(),
    )
}

#[test]
fn live_tcp_full_flow() {
    let addr = "127.0.0.1:18099";
    let mut cfg = Config::default();
    cfg.pow.bits = 8;
    cfg.second_gate.enabled = true;
    cfg.rate_limit = RateLimitConfig { enabled: true, burst: 50, refill_per_second: 10.0, max_keys: 1000 };
    let c = Arc::new(Captcha::new(cfg).unwrap());
    let server = c.clone();
    std::thread::spawn(move || {
        shanhe_captcha::http::serve(addr, move |req| server.handle(&req)).unwrap();
    });
    std::thread::sleep(Duration::from_millis(300));

    let (st, ch) = http(addr, "GET", "/captcha/challenge", None, "live-dev");
    assert_eq!(st, 200);
    let id = ch.str_or("id", "");
    let pow = ch.get("pow").unwrap();
    let prefix = pow.str_or("prefix", "");
    let bits = pow.get("bits").unwrap().as_i64().unwrap() as u32;
    let mut n = 0u64;
    let nonce = loop {
        let cand = n.to_string();
        let sum = shanhe_captcha::sha256::sha256(format!("{}{}", prefix, cand).as_bytes());
        if shanhe_captcha::sha256::leading_zero_bits(&sum) >= bits {
            break cand;
        }
        n += 1;
    };
    let raw = c.store().get(&format!("sc:ch:{}", id)).unwrap();
    let answer = json::parse(&String::from_utf8_lossy(&raw)).unwrap().num_or("answerX", 0.0);

    std::thread::sleep(Duration::from_millis(300));
    let tr = trail(answer);
    let body = obj(vec![
        ("id", s(&id)),
        ("x", J::Num(answer)),
        ("trail", trail_json(&tr)),
        ("nonce", s(&nonce)),
        ("behavior", obj(vec![("pointerType", s("mouse")), ("events", J::Num(tr.len() as f64)), ("trusted", J::Num(tr.len() as f64)), ("coalesced", J::Num((tr.len() + 8) as f64))])),
    ]);
    let (st, res) = http(addr, "POST", "/captcha/verify", Some(&body.dump()), "live-dev");
    assert_eq!(st, 200);
    assert_eq!(res.get("ok").and_then(|v| v.as_bool()), Some(true), "{:?}", res);
    let plain_id = res.str_or("nextId", "");

    std::thread::sleep(Duration::from_millis(300));
    let tr2 = trail(100.0);
    let body2 = obj(vec![
        ("id", s(&plain_id)),
        ("x", J::Num(100.0)),
        ("trail", trail_json(&tr2)),
        ("behavior", obj(vec![("pointerType", s("mouse")), ("events", J::Num(tr2.len() as f64)), ("trusted", J::Num(tr2.len() as f64)), ("coalesced", J::Num((tr2.len() + 8) as f64))])),
    ]);
    let (st, res2) = http(addr, "POST", "/captcha/verify", Some(&body2.dump()), "live-dev");
    assert_eq!(st, 200);
    let ticket = res2.str_or("ticket", "");
    assert!(!ticket.is_empty());

    // 业务接口消费票据：示例同款逻辑。
    let login_body = obj(vec![("ticket", s(&ticket))]).dump();
    let login_req = shanhe_captcha::HttpRequest {
        method: "POST".into(),
        path: "/api/login".into(),
        headers: vec![("User-Agent".into(), "live-test".into()), ("X-Captcha-Client".into(), "live-dev".into())],
        remote_addr: "127.0.0.1".into(),
        body: login_body.into_bytes(),
    };
    let info = c.consume_ticket_for(&ticket, &login_req).unwrap();
    assert_eq!(info.challenge_id, plain_id);
    assert!(c.consume_ticket_for(&ticket, &login_req).is_err());
    c.close();
}