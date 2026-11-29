<template>
  <div class="pg">
    <header class="top">
      <div class="brand">山河验证码 <span class="sub">在线体验</span></div>
      <span class="badge">演示模式</span>
      <a class="gh" href="https://github.com/shanheinfo/shanhe-captcha" target="_blank" rel="noopener">GitHub ↗</a>
    </header>

    <p class="note">本页的校验在浏览器内模拟，用来体验交互和看接入文档；真实校验由 Go 服务端完成，缺口坐标不出服务端。</p>

    <nav class="tabs">
      <button :class="{ on: tab === 'play' }" @click="tab = 'play'">交互体验</button>
      <button :class="{ on: tab === 'docs' }" @click="tab = 'docs'">接入文档</button>
    </nav>

    <section v-if="tab === 'play'" class="cols">
      <div class="card">
        <h2>登录走一遍完整流程</h2>
        <label class="field">账号<input v-model="user" placeholder="随便填" /></label>
        <label class="field">密码<input v-model="pass" type="password" placeholder="随便填" /></label>
        <ShanheCaptcha api-base="/captcha" @success="onTicket" @fail="onFail" />
        <button class="login" :disabled="!ticket" @click="doLogin">登录</button>
        <pre v-if="loginResult" class="code">{{ loginResult }}</pre>
        <p v-if="ticket" class="hint">拿到票据了，点登录消费它；再点一次会看到重放被拒。</p>
      </div>
      <aside class="side">
        <h3>流程</h3>
        <ol class="steps">
          <li>拖拼图，缺口可能有多个，按背景边缘选</li>
          <li>组件自动解 PoW 小题</li>
          <li>第二道无图滑块，拖到最右</li>
          <li>拿一次性票据，业务接口消费即作废</li>
        </ol>
        <h3>请求日志</h3>
        <ul class="log">
          <li v-for="(l, i) in logs" :key="i">{{ l }}</li>
          <li v-if="!logs.length" class="empty">拖动滑块后这里会记录每一步</li>
        </ul>
      </aside>
    </section>

    <section v-else class="docs">
      <nav class="tabs sub">
        <button :class="{ on: doc === 'root' }" @click="doc = 'root'">总览</button>
        <button :class="{ on: doc === 'vue' }" @click="doc = 'vue'">Vue 组件</button>
        <button :class="{ on: doc === 'go' }" @click="doc = 'go'">Go 后端</button>
      </nav>
      <article class="md" v-html="rendered"></article>
    </section>

    <footer class="foot">MIT · shanheinfo/shanhe-captcha · 静态部署于 GitHub Pages</footer>
  </div>
</template>

<script setup lang="ts">
import { computed, ref } from 'vue'
import { marked } from 'marked'
import { ShanheCaptcha, captchaClientHeader } from '../src'
import { installMock, onMockEvent } from './mock'
import { hl } from './highlight'
import rootMd from '../../README.md?raw'
import vueMd from '../README.md?raw'
import goMd from '../../backend-go/README.md?raw'

installMock()

const tab = ref<'play' | 'docs'>('play')
const doc = ref<'root' | 'vue' | 'go'>('root')
const user = ref('')
const pass = ref('')
const ticket = ref('')
const loginResult = ref('')
const logs = ref<string[]>([])

onMockEvent((line) => {
  logs.value.push(line)
  if (logs.value.length > 40) logs.value.shift()
})

function onTicket(t: string) {
  ticket.value = t
  loginResult.value = ''
}

function onFail(code: string) {
  logs.value.push(`${new Date().toLocaleTimeString('zh-CN', { hour12: false })}  组件收到失败码 ${code}`)
}

async function doLogin() {
  const resp = await fetch('/api/login', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json', ...captchaClientHeader() },
    body: JSON.stringify({ ticket: ticket.value, user: user.value || 'demo' }),
  })
  loginResult.value = `HTTP ${resp.status}\n${JSON.stringify(await resp.json(), null, 2)}`
}

function unesc(s: string): string {
  return s.replace(/&lt;/g, '<').replace(/&gt;/g, '>').replace(/&quot;/g, '"').replace(/&#39;/g, "'").replace(/&amp;/g, '&')
}

const rendered = computed(() => {
  const src = doc.value === 'root' ? rootMd : doc.value === 'vue' ? vueMd : goMd
  const html = marked.parse(src, { async: false }) as string
  return html.replace(/<pre><code(?: class="language-[^"]*")?>([\s\S]*?)<\/code><\/pre>/g, (_m, inner: string) => {
    return `<pre class="code"><code>${hl(unesc(inner))}</code></pre>`
  })
})
</script>

<style>
.pg { max-width: 1060px; margin: 0 auto; padding: 28px 20px 40px; color: #1f2733; font: 15px/1.65 -apple-system, "PingFang SC", "Microsoft YaHei", sans-serif; }
.top { display: flex; align-items: center; gap: 12px; }
.brand { font-size: 20px; font-weight: 700; }
.brand .sub { font-size: 14px; font-weight: 400; color: #69727f; margin-left: 6px; }
.badge { font-size: 12px; padding: 2px 10px; border-radius: 999px; background: #fff7ed; color: #c2410c; border: 1px solid #fed7aa; }
.gh { margin-left: auto; color: #2563eb; text-decoration: none; font-size: 14px; }
.note { margin: 14px 0 18px; padding: 10px 14px; background: #f0f6ff; border: 1px solid #dbeafe; border-radius: 8px; color: #3b5b8c; font-size: 13px; }
.tabs { display: flex; gap: 8px; margin-bottom: 18px; }
.tabs button { border: 1px solid #e3e8ef; background: #fff; border-radius: 999px; padding: 6px 18px; font-size: 14px; color: #4b5563; cursor: pointer; }
.tabs button.on { background: #1f2733; border-color: #1f2733; color: #fff; }
.tabs.sub { margin: 0 0 14px; }
.cols { display: grid; grid-template-columns: 400px 1fr; gap: 20px; align-items: start; }
@media (max-width: 860px) { .cols { grid-template-columns: 1fr; } }
.card { background: #fff; border: 1px solid #e3e8ef; border-radius: 12px; padding: 20px; }
.card h2 { font-size: 16px; margin: 0 0 14px; }
.field { display: block; font-size: 13px; color: #69727f; margin-bottom: 10px; }
.field input { display: block; width: 100%; box-sizing: border-box; margin-top: 4px; padding: 8px 10px; border: 1px solid #e3e8ef; border-radius: 8px; font-size: 14px; }
.login { width: 100%; margin-top: 14px; padding: 9px 0; border: 0; border-radius: 8px; background: #2563eb; color: #fff; font-size: 15px; cursor: pointer; }
.login:disabled { background: #c7d2fe; cursor: not-allowed; }
.hint { font-size: 12px; color: #69727f; margin: 10px 0 0; }
.side h3 { font-size: 14px; margin: 0 0 8px; }
.steps { margin: 0 0 18px; padding-left: 20px; color: #4b5563; font-size: 13px; }
.steps li { margin-bottom: 4px; }
.log { list-style: none; margin: 0; padding: 10px 12px; background: #fff; border: 1px solid #e3e8ef; border-radius: 10px; font: 12px/1.8 ui-monospace, Menlo, monospace; color: #4b5563; max-height: 260px; overflow: auto; }
.log .empty { color: #9aa5b3; }
.code { background: #f6f8fa; border: 1px solid #e3e8ef; border-radius: 8px; padding: 10px 12px; font: 12px/1.7 ui-monospace, Menlo, monospace; overflow: auto; }
.tk-k { color: #7c3aed; }
.tk-s { color: #16a34a; }
.tk-c { color: #9aa5b3; }
.tk-n { color: #d97706; }
.docs .md { background: #fff; border: 1px solid #e3e8ef; border-radius: 12px; padding: 24px 28px; }
.md h1 { font-size: 22px; }
.md h2 { font-size: 17px; margin-top: 26px; border-bottom: 1px solid #eef1f5; padding-bottom: 6px; }
.md h3 { font-size: 15px; }
.md table { border-collapse: collapse; font-size: 13px; }
.md th, .md td { border: 1px solid #e3e8ef; padding: 6px 10px; }
.md code { background: #f6f8fa; border-radius: 4px; padding: 1px 5px; font-size: 13px; }
.md pre code { background: none; padding: 0; }
.md img { max-width: 340px; border-radius: 8px; }
.foot { margin-top: 26px; font-size: 12px; color: #9aa5b3; }
</style>