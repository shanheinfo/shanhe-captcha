// 示例服务：验证码接口、演示站静态文件和登录接口。
// 在 backend-rust 下执行 cargo run --example server，打开 http://127.0.0.1:8091。
// 演示站文件在 ../frontend/demo-dist，改前端后先执行 npm run build:demo。

use std::path::{Path, PathBuf};
use std::sync::Arc;

use shanhe_captcha::json::{obj, s, J};
use shanhe_captcha::{Captcha, Config, HttpRequest, HttpResponse, RateLimitConfig};

fn main() {
    let mut addr = "127.0.0.1:8091".to_string();
    let mut dist = "../frontend/demo-dist".to_string();
    let args: Vec<String> = std::env::args().collect();
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--addr" if i + 1 < args.len() => {
                addr = args[i + 1].clone();
                i += 2;
            }
            "--dist" if i + 1 < args.len() => {
                dist = args[i + 1].clone();
                i += 2;
            }
            _ => i += 1,
        }
    }

    let mut cfg = Config::default();
    cfg.debug = true;
    cfg.attempts_per_challenge = 1;
    cfg.second_gate.enabled = true;
    cfg.rate_limit = RateLimitConfig { enabled: true, burst: 30, refill_per_second: 1.0, max_keys: 10000 };
    cfg.on_event = Some(Arc::new(|e| match e.kind.as_str() {
        "success" => eprintln!("[captcha] success challenge={} elapsed={}ms", e.challenge_id, e.elapsed.as_millis()),
        "failure" => eprintln!("[captcha] failure challenge={} code={} elapsed={}ms", e.challenge_id, e.reason, e.elapsed.as_millis()),
        "rate_limited" => eprintln!("[captcha] rate limited ip={}", e.ip),
        _ => {}
    }));

    let captcha = Arc::new(Captcha::new(cfg).expect("create captcha"));
    if !Path::new(&dist).exists() {
        eprintln!("静态目录 {:?} 不存在，先执行 cd ../frontend && npm run build:demo", dist);
    }
    let dist = PathBuf::from(dist);
    eprintln!("demo on http://{}", addr);

    let c = captcha.clone();
    shanhe_captcha::http::serve(&addr, move |req| route(&c, &dist, req)).expect("serve");
}

fn route(c: &Arc<Captcha>, dist: &Path, req: HttpRequest) -> HttpResponse {
    if req.path == "/api/login" {
        if req.method != "POST" {
            return HttpResponse::json(405, obj(vec![("ok", J::Bool(false)), ("message", s("method not allowed"))]));
        }
        if req.body.len() > 4096 {
            return HttpResponse::json(400, obj(vec![("ok", J::Bool(false)), ("message", s("请求格式不对"))]));
        }
        let Some(v) = shanhe_captcha::json::parse(&String::from_utf8_lossy(&req.body)) else {
            return HttpResponse::json(400, obj(vec![("ok", J::Bool(false)), ("message", s("请求格式不对"))]));
        };
        let ticket = v.str_or("ticket", "");
        // 执行业务动作前先消费一次性票据，并核对客户端。
        match c.consume_ticket_for(&ticket, &req) {
            Err(_) => HttpResponse::json(403, obj(vec![("ok", J::Bool(false)), ("message", s("票据无效、已过期或已被使用"))])),
            Ok(info) => HttpResponse::json(
                200,
                obj(vec![
                    ("ok", J::Bool(true)),
                    ("message", s("人机验证通过，已登录（演示）")),
                    ("challengeId", s(&info.challenge_id)),
                    ("clientKey", s(&info.client_key)),
                ]),
            ),
        }
    } else if req.path == "/api/health" {
        HttpResponse::json(200, obj(vec![("ok", J::Bool(true)), ("version", s(shanhe_captcha::VERSION))]))
    } else if req.path.starts_with("/captcha/") {
        c.handle(&req)
    } else {
        serve_static(dist, &req)
    }
}

fn serve_static(dist: &Path, req: &HttpRequest) -> HttpResponse {
    if req.method != "GET" && req.method != "HEAD" {
        return HttpResponse::json(405, obj(vec![("error", s("method_not_allowed"))]));
    }
    let rel = req.path.trim_start_matches('/');
    let rel = if rel.is_empty() { "index.html" } else { rel };
    if rel.split('/').any(|p| p == ".." || p == "." || p.is_empty()) {
        return HttpResponse::json(404, obj(vec![("error", s("not_found"))]));
    }
    let path = dist.join(rel);
    let Ok(data) = std::fs::read(&path) else {
        return HttpResponse::json(404, obj(vec![("error", s("not_found"))]));
    };
    let mime = match path.extension().and_then(|e| e.to_str()).unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "svg" => "image/svg+xml",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        _ => "application/octet-stream",
    };
    HttpResponse {
        status: 200,
        headers: vec![("Content-Type".into(), mime.into()), ("Cache-Control".into(), "no-cache".into())],
        body: data,
    }
}