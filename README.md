# 山河验证码

滑块验证码。前端 Vue 3，后端 Go 与 Rust 双实现，都是零第三方依赖。

图片在服务端生成，缺口坐标只存在服务端。前端拖动、采集轨迹、解一道 PoW 小题，通过后拿一张绑定客户端的一次性票据，业务接口消费即作废。

在线体验（演示模式，校验在浏览器内模拟）：<https://shanheinfo.github.io/shanhe-captcha/>

![](docs/sample.png)

## 功能

- 每次请求生成新图，不用固定图库；默认 3 个假缺口，第一个与真缺口同排
- 下发碎片经过形变、模糊、色偏，不能直接当模板去背景里匹配
- 拖动轨迹检查、行为评分、按 IP 段限流、PoW（默认开启 18 bit）
- 可选第二道无图滑块
- 一次性票据绑定 IP 段 + UA + 设备标识，60 秒过期，消费即作废
- 存储、限流器、图片生成器都是可替换接口，多实例接共享存储
- 反向代理按可信网段解析 X-Forwarded-For
- Vue 组件样式限定在自身根节点内，不污染宿主页面

## 目录

| 路径 | 内容 |
| --- | --- |
| `frontend/` | Vue 3 组件、示例页和 npm 包 |
| `backend-go/` | Go 后端，独立模块 |
| `backend-rust/` | Rust 后端，独立 crate |
| `docs/` | 文档截图 |

## 装进自己项目

前端组件：

```bash
npm i shanhe-captcha-vue
```

Go 后端：

```bash
go get github.com/shanheinfo/shanhe-captcha/backend-go@v0.1.2
```

Rust 后端：

```bash
cargo add shanhe-captcha --git https://github.com/shanheinfo/shanhe-captcha
```

组件属性、事件和文案覆盖见 [Vue 组件](frontend/README.md)；挂载、配置和票据消费见 [Go 后端](backend-go/README.md) 与 [Rust 后端](backend-rust/README.md)。

## 跑起来

```bash
cd frontend
npm install
npm run build:demo

cd ../backend-go
go run ./example
```

打开 <http://127.0.0.1:8090>。示例页走拖动、校验、票据、登录消费的完整流程。不想本地跑就直接开在线体验：<https://shanheinfo.github.io/shanhe-captcha/>。

Rust 版示例：

```bash
cd backend-rust
cargo run --example server
```

打开 <http://127.0.0.1:8091>，同一套演示站接 Rust 后端。

## 文档

- [Go 后端](backend-go/README.md)：接口、配置、部署形态、存储与限流扩展
- [Rust 后端](backend-rust/README.md)：框架接入、配置、与 Go 版的差异
- [Vue 组件](frontend/README.md)：属性、事件、主题变量、文案

## 协议

MIT