# 山河验证码 · Rust 后端

滑块验证码服务端，零第三方依赖：SHA-256、PNG/JPEG 编码、HTTP 服务、系统随机源都是手写实现。判定口径与 [Go 后端](../backend-go/README.md) 一致，前端组件不用改。

缺口坐标只存在服务端内存里。校验通过发一张绑定客户端的一次性票据，业务接口消费即作废。

## 装进自己项目

```bash
cargo add shanhe-captcha --git https://github.com/shanheinfo/shanhe-captcha
```

库不绑定任何 Web 框架。把请求转成 `HttpRequest` 调 `handle`，把响应转回去即可。axum 示例：

```rust
use std::net::SocketAddr;
use std::sync::Arc;
use axum::{extract::{ConnectInfo, State}, http::{HeaderMap, Method, Uri}, body::Bytes, Router, routing::any};
use shanhe_captcha::{Captcha, Config, HttpRequest};

async fn captcha(
    State(c): State<Arc<Captcha>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
    body: Bytes,
) -> axum::response::Response {
    let req = HttpRequest {
        method: method.as_str().into(),
        path: uri.path().into(),
        headers: headers.iter()
            .map(|(k, v)| (k.as_str().to_string(), v.to_str().unwrap_or("").to_string()))
            .collect(),
        remote_addr: addr.ip().to_string(),
        body: body.to_vec(),
    };
    let resp = c.handle(&req);
    let mut out = axum::response::Response::builder().status(resp.status);
    for (k, v) in resp.headers {
        out = out.header(k, v);
    }
    out.body(axum::body::Body::from(resp.body)).unwrap()
}

let c = Arc::new(Captcha::new(Config::default()).unwrap());
let app = Router::new()
    .route("/captcha/challenge", any(captcha))
    .route("/captcha/verify", any(captcha))
    .with_state(c);
```

业务接口在执行动作前消费票据：

```rust
let info = c.consume_ticket_for(&ticket, &req)?; // 无效、过期、已用、客户端不一致都返回 Err
// 消费成功才执行登录 / 下单 / 发短信
```

`consume_ticket` 不核对客户端，`consume_ticket_for` 核对；核对失败也会作废这张票。

## 接口

挂在 `Config::prefix`（默认 `/captcha`）下：

| 接口 | 方法 | 说明 |
| --- | --- | --- |
| `/captcha/challenge` | GET | 下发挑战：背景、碎片、尺寸、假缺口数、容差、PoW 题。不含答案 |
| `/captcha/verify` | POST | 提交 `{id, x, trail, nonce, behavior}`。拼图阶段 x 是图片像素偏移；第二道是百分比 0-100 |

校验失败返回 `{ok:false, code, retry:true}`，code 有 `bad_request / invalid / client_mismatch / expired / too_fast / pow / trail / mismatch / behavior`。开了第二道时拼图通过返回 `{ok:true, next:"plain", nextId}`，前端拿 `nextId` 再提交一次；最终通过返回 `{ok:true, ticket}`。

轨迹点 `{t, x, y}`：t 毫秒、x/y 相对拖动起点的图片像素。behavior 是前端采集的事件信号 `{pointerType, events, trusted, coalesced, keyboard}`。

## 配置

`Config::default()` 与 Go 版 `DefaultConfig()` 同值：

| 项 | 默认 | 说明 |
| --- | --- | --- |
| `width / height / piece_size` | 320 / 160 / 48 | 图与碎片尺寸 |
| `decoys` | 3 | 假缺口数，最大 3；第一个与真缺口同排 |
| `tolerance` | 4 | 像素容差 |
| `challenge_ttl / ticket_ttl` | 90s / 60s | 挑战与票据寿命 |
| `min_solve_duration` | 250ms | 低于此时长判 `too_fast` |
| `attempts_per_challenge` | 1 | 每张图允许提交次数 |
| `bind_to_client` | true | 挑战与票据绑定 IP 段 + UA + 设备标识 |
| `client_ip_prefix_v4 / v6` | /24 / /64 | 客户端指纹与限流的 IP 段 |
| `verify_trail / min_trail_points` | true / 8 | 轨迹检查与最少点数 |
| `max_speed_px_per_ms` | 10 | 轨迹瞬时速度上限 |
| `pow` | 开启 18 bit | 前端求解器按 32 位前导零实现，上限 32 |
| `behavior.min_score` | 45 | 行为评分阈值，0-100 |
| `rate_limit` | burst 8、0.5/s | 按 IP 段令牌桶 |
| `second_gate.enabled` | false | 拼图后的第二道无图滑块 |
| `max_body_bytes` | 128KiB | 校验请求体上限 |

`store`、`limiter`、`generator` 是可替换接口：多实例部署换共享存储（Redis 等），实现 `Store` 传进来即可。`trusted_proxy_cidrs` 非空时只信任这些网段的 X-Forwarded-For，从右往左取第一个不在网段内的 IP。

## 跑起来

```bash
cd backend-rust
cargo run --example server
```

打开 <http://127.0.0.1:8091>。示例服务用标准库手写 HTTP/1.1，serve 演示站（`../frontend/demo-dist`，先 `cd ../frontend && npm run build:demo`）、验证码接口和登录消费。生产环境建议按上面的 axum 方式接进现有框架，示例服务只作演示与轻量部署。

测试：

```bash
cargo test
```

覆盖 SHA-256 向量、PNG/JPEG 编码、轨迹与行为评分、失败码、票据重放、限流、CORS，以及走真实 TCP 的全流程。

## 与 Go 版的差异

- 背景 JPEG（质量 82）、碎片 PNG，与 Go 版格式一致；编码器手写，体积与 Go 标准库略有出入
- 随机源：unix 读 `/dev/urandom`，Windows 调 `BCryptGenRandom`；其它平台退化为时间混合，仅影响不可预测性强度
- 自带 HTTP 服务是演示级：每连接一线程、响应后关闭，不做 keep-alive 与 TLS

安全模型与判定口径见 [Go 后端 README](../backend-go/README.md)，两边保持一致。

## 协议

MIT