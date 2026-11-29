// 体验站内嵌文档：面向使用者，内容对照源码整理，链接一律绝对地址。
export const quickstart = `# 快速开始

两个包：前端组件 \`shanhe-captcha-vue\`（npm），后端 \`backend-go\`（Go module，只用标准库）。当前版本 0.1.2。

## 安装

\`\`\`bash
npm i shanhe-captcha-vue
go get github.com/shanheinfo/shanhe-captcha/backend-go@v0.1.2
\`\`\`

## 挂载后端

\`\`\`go
import (
    "net/http"

    shanhecaptcha "github.com/shanheinfo/shanhe-captcha/backend-go"
)

func main() {
    c, err := shanhecaptcha.New(shanhecaptcha.DefaultConfig())
    if err != nil {
        panic(err)
    }
    defer c.Close()

    mux := http.NewServeMux()
    c.Mount(mux, "/captcha")
    http.ListenAndServe(":8080", mux)
}
\`\`\`

挂好后有两个接口：\`GET /captcha/challenge\` 取挑战，\`POST /captcha/verify\` 提交校验。从 \`DefaultConfig()\` 出发改字段；\`New(Config{})\` 也能跑，但校验开关都是关的。

## 使用组件

\`\`\`vue
<template>
  <ShanheCaptcha api-base="/captcha" @success="onPass" />
</template>

<script setup lang="ts">
import { ShanheCaptcha, captchaClientHeader } from 'shanhe-captcha-vue'
import 'shanhe-captcha-vue/style.css'

function onPass(ticket: string) {
  fetch('/api/login', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json', ...captchaClientHeader() },
    body: JSON.stringify({ ticket }),
  })
}
</script>
\`\`\`

PoW 和第二道滑块都由组件自动处理，业务侧只等 \`success\`。

## 消费票据

\`\`\`go
mux.Handle("/api/login", c.TicketGuard("X-Captcha-Ticket")(
    http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
        // 票据已核对并消费，执行业务动作
    }),
))
\`\`\`

票据一次性，60 秒过期，消费即作废。票据放 body 时用 \`c.ConsumeTicketFor(r.Context(), ticket, r)\` 手动消费。
`

export const componentRef = `# 组件参考

## 属性

| 属性 | 类型 | 默认 | 说明 |
| --- | --- | --- | --- |
| \`api-base\` | string | \`/captcha\` | 后端挂载路径 |
| \`width\` | number | 344 | 组件总宽，图片区域约 320 |
| \`theme\` | \`light \\| dark \\| auto\` | \`light\` | auto 跟随系统 |
| \`disabled\` | boolean | false | 禁用 |
| \`auto-load\` | boolean | true | 挂载后自动拉挑战 |
| \`texts\` | object | 内置中文 | 逐条覆盖文案 |
| \`headers\` | HeadersInit | — | 额外请求头 |
| \`request-init\` | RequestInit | — | 传给 fetch 的配置 |

## 事件与方法

- \`success(ticket)\`：拿到一次性票据
- \`fail(code)\`：服务端拒绝，附失败码
- \`stage('puzzle' | 'plain')\`：第二道校验切换
- \`refresh\`：换了一张
- \`error(err)\`：网络或请求异常，429 时组件显示「操作过于频繁」

实例方法：\`refresh()\`、\`reset()\`、\`getTicket()\`。

## 文案与主题

\`texts\` 按 key 覆盖，例如 \`{ hint: '拖动完成拼图' }\`；全部 key 见源码 \`src/types.ts\` 的 \`defaultTexts\`。

配色走 CSS 变量，在外层覆盖：

\`\`\`css
.my-page .shc-root {
  --shc-accent: #7c3aed;
  --shc-bg: #ffffff;
  --shc-text: #1f2733;
  --shc-track: #f1f4f8;
}
\`\`\`

## 命名与隔离

类名统一 \`shc-\` 前缀，全部选择器限定在根节点 \`.shc-root\` 内，不命中宿主页面同名 class。设备标识存 localStorage 键 \`shanhe-captcha-client-id\`，请求头 \`X-Captcha-Client\`；业务请求用 \`captchaClientHeader()\` 带同一个标识。

## 只用请求逻辑

\`\`\`ts
import { fetchChallenge, verifyChallenge } from 'shanhe-captcha-vue'

const ch = await fetchChallenge({ apiBase: '/captcha' })
const res = await verifyChallenge({ id: ch.id, x: offset, trail, behavior })
\`\`\`
`

export const serverRef = `# 服务端参考

## 接口

\`GET {prefix}/challenge\` 返回一张挑战，缺口位置不在响应里；\`HEAD\` 只返回头。触发限流返回 429。

| 字段 | 说明 |
| --- | --- |
| \`id\` | 挑战标识 |
| \`mode\` | \`puzzle\` 拼图 / \`plain\` 第二道无图滑块 |
| \`background\` / \`piece\` | data URL 背景图与碎片 |
| \`width\` / \`height\` | 背景尺寸 |
| \`pieceX\` / \`pieceY\` / \`pieceWidth\` / \`pieceHeight\` | 碎片初始位置与尺寸 |
| \`decoys\` | 假缺口数量，仅用于提示 |
| \`tolerance\` | 命中容差（像素） |
| \`expiresIn\` | 挑战有效期（秒） |
| \`pow\` | PoW 小题：\`algo\`、\`prefix\`、\`bits\` |

\`POST {prefix}/verify\` 提交 \`{ id, x, y?, trail?, nonce?, behavior? }\`。\`x\` 在拼图阶段是图片像素偏移，在 plain 阶段是 0-100 的百分比。响应 \`{ ok, ticket?, code?, retry?, next?, nextId?, score? }\`；\`next="plain"\` 时用 \`nextId\` 走第二道。

失败码：\`bad_request\`、\`invalid\`、\`client_mismatch\`、\`expired\`、\`too_fast\`、\`pow\`、\`trail\`、\`mismatch\`、\`behavior\`。

## 配置（DefaultConfig 默认值）

| 字段 | 默认 | 说明 |
| --- | --- | --- |
| \`Width\` / \`Height\` | 320 / 160 | 背景尺寸 |
| \`PieceSize\` | 48 | 碎片边长 |
| \`Decoys\` | 3 | 假缺口数，第一个与真缺口同排 |
| \`Tolerance\` | 4 | 命中容差 |
| \`ChallengeTTL\` | 90s | 挑战有效期 |
| \`TicketTTL\` | 60s | 票据有效期 |
| \`MinSolveDuration\` | 250ms | 最短作答时间 |
| \`AttemptsPerChallenge\` | 1 | 每张图提交次数 |
| \`BindToClient\` | true | 票据绑定客户端 |
| \`ClientIPPrefixV4\` / \`V6\` | /24 / /64 | 票据绑定的 IP 段 |
| \`VerifyTrail\` | true | 轨迹检查 |
| \`MinTrailPoints\` | 8 | 轨迹最少点数 |
| \`MaxSpeedPxPerMs\` | 10 | 轨迹速度上限 |
| \`RateLimit\` | burst 8，0.5/s | 按客户端键限流 |
| \`PoW\` | 开启，18 bit | 工作量证明 |
| \`Behavior.MinScore\` | 45 | 行为评分下限 |

反向代理场景设 \`TrustedProxyCIDRs\`：只信任这些网段转发的 \`X-Forwarded-For\`，从右往左取第一个不在网段内的 IP。

## 安全机制

- 缺口坐标只存服务端，响应里没有答案
- 碎片经形变、模糊、色偏，不能直接当模板匹配
- 轨迹检查 + 行为评分 + 最短作答时间
- PoW 默认开启，脚本批量请求要先算题
- 票据绑定 IP 段 + UA + 设备标识，一次性，消费即作废

## 部署形态

存储、限流器、图片生成器都是接口：多实例接共享存储实现 \`Store\`，限流可换 \`RateLimiter\` 接外部实现。票据消费放在业务接口执行动作之前。
`