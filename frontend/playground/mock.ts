// 浏览器内模拟后端：只供 Pages 体验页使用，真实部署请接 Go 后端。
import type { Challenge, VerifyPayload, VerifyResponse } from '../src/types'

const W = 320
const H = 180

interface Slot {
  targetX: number
  mode: 'puzzle' | 'plain'
}

const slots = new Map<string, Slot>()
const tickets = new Set<string>()
const listeners: Array<(line: string) => void> = []

export function onMockEvent(fn: (line: string) => void) {
  listeners.push(fn)
}

function log(line: string) {
  const t = new Date().toLocaleTimeString('zh-CN', { hour12: false })
  listeners.forEach((fn) => fn(`${t}  ${line}`))
}

function rid() {
  return Array.from(crypto.getRandomValues(new Uint8Array(8)), (b) => b.toString(16).padStart(2, '0')).join('')
}

function puzzlePath(ctx: CanvasRenderingContext2D, x: number, y: number, w: number, h: number) {
  const t = w * 0.2
  ctx.beginPath()
  ctx.moveTo(x, y)
  ctx.lineTo(x + w * 0.35, y)
  ctx.arc(x + w * 0.5, y, t, Math.PI, 0, false)
  ctx.lineTo(x + w, y)
  ctx.lineTo(x + w, y + h * 0.35)
  ctx.arc(x + w, y + h * 0.5, t, -Math.PI / 2, Math.PI / 2, false)
  ctx.lineTo(x + w, y + h)
  ctx.lineTo(x, y + h)
  ctx.closePath()
  return t
}

function makePuzzle(): Challenge {
  const bg = document.createElement('canvas')
  bg.width = W
  bg.height = H
  const ctx = bg.getContext('2d')!
  const hue = Math.floor(Math.random() * 360)
  const g = ctx.createLinearGradient(0, 0, W, H)
  g.addColorStop(0, `hsl(${hue} 45% 62%)`)
  g.addColorStop(1, `hsl(${(hue + 70) % 360} 50% 40%)`)
  ctx.fillStyle = g
  ctx.fillRect(0, 0, W, H)
  for (let i = 0; i < 14; i++) {
    ctx.fillStyle = `hsla(${(hue + i * 25) % 360} 60% ${30 + i * 3}% / 0.35)`
    ctx.beginPath()
    ctx.arc(Math.random() * W, Math.random() * H, 12 + Math.random() * 30, 0, Math.PI * 2)
    ctx.fill()
  }

  const pw = 52
  const ph = 52
  const targetX = 90 + Math.floor(Math.random() * 150)
  const targetY = 30 + Math.floor(Math.random() * 80)
  const clean = document.createElement('canvas')
  clean.width = W
  clean.height = H
  clean.getContext('2d')!.drawImage(bg, 0, 0)

  const holes = [[targetX, targetY]]
  while (holes.length < 3) {
    const x = 20 + Math.floor(Math.random() * (W - 90))
    const y = 15 + Math.floor(Math.random() * (H - 80))
    if (holes.every(([hx, hy]) => Math.abs(hx - x) > 60 || Math.abs(hy - y) > 40)) holes.push([x, y])
  }
  for (const [x, y] of holes) {
    puzzlePath(ctx, x, y, pw, ph)
    ctx.fillStyle = 'rgba(18, 24, 32, 0.55)'
    ctx.fill()
    ctx.strokeStyle = 'rgba(255, 255, 255, 0.35)'
    ctx.lineWidth = 1.5
    ctx.stroke()
  }

  const t = pw * 0.2
  const piece = document.createElement('canvas')
  piece.width = pw + 2 * t
  piece.height = ph + 2 * t
  const pctx = piece.getContext('2d')!
  puzzlePath(pctx, t, t, pw, ph)
  pctx.save()
  pctx.clip()
  pctx.drawImage(clean, t - targetX, t - targetY)
  pctx.restore()
  puzzlePath(pctx, t, t, pw, ph)
  pctx.strokeStyle = 'rgba(255, 255, 255, 0.7)'
  pctx.lineWidth = 1.5
  pctx.stroke()

  const id = rid()
  // 组件上报的 x 是拖动偏移；碎片画布带 t 的外边距，期望偏移要补上。
  slots.set(id, { targetX: targetX + t, mode: 'puzzle' })
  // 演示模式调试用：验收脚本读 DOM 拿目标位置。
  document.documentElement.dataset.mockTarget = String(targetX)
  log(`GET /captcha/challenge → ${id.slice(0, 8)}（puzzle，2 个假缺口）`)
  return {
    id,
    mode: 'puzzle',
    background: bg.toDataURL('image/jpeg', 0.9),
    piece: piece.toDataURL('image/png'),
    width: W,
    height: H,
    pieceX: -t,
    pieceY: targetY - t,
    pieceWidth: piece.width,
    pieceHeight: piece.height,
    decoys: 2,
    tolerance: 6,
    expiresIn: 90,
    pow: { algo: 'sha256', prefix: rid(), bits: 10 },
  }
}

function verify(payload: VerifyPayload): VerifyResponse {
  const slot = slots.get(payload.id)
  if (!slot) return { ok: false, code: 'invalid', retry: false }
  const trailOk = (payload.trail?.length ?? 0) >= 6
  if (slot.mode === 'puzzle') {
    const hit = Math.abs(payload.x - slot.targetX) <= 6 && trailOk
    log(`POST /captcha/verify → x=${Math.round(payload.x)}，${hit ? '命中' : '未命中'}`)
    if (!hit) return { ok: false, code: 'mismatch', retry: true }
    slots.delete(payload.id)
    const nextId = rid()
    slots.set(nextId, { targetX: 0, mode: 'plain' })
    return { ok: true, next: 'plain', nextId }
  }
  // plain 阶段组件上报的 x 是百分比（0-100），不是像素。
  const done = payload.x >= 95 && trailOk
  log(`POST /captcha/verify → 第二道 x=${Math.round(payload.x)}，${done ? '通过' : '未到末端'}`)
  if (!done) return { ok: false, code: 'mismatch', retry: true }
  slots.delete(payload.id)
  const ticket = rid() + rid()
  tickets.add(ticket)
  log(`签发一次性票据 ${ticket.slice(0, 12)}…`)
  return { ok: true, ticket }
}

function login(body: { ticket?: string }): Response {
  const ticket = body?.ticket ?? ''
  if (tickets.delete(ticket)) {
    log('POST /api/login → 票据消费成功，返回登录结果')
    return json({ ok: true, user: 'demo', note: '票据已消费，重放无效' })
  }
  log('POST /api/login → 票据无效或已消费，403')
  return json({ ok: false, code: 'ticket_invalid' }, 403)
}

function json(data: unknown, status = 200): Response {
  return new Response(JSON.stringify(data), {
    status,
    headers: { 'Content-Type': 'application/json' },
  })
}

export function installMock() {
  const orig = window.fetch.bind(window)
  window.fetch = async (input: RequestInfo | URL, init?: RequestInit): Promise<Response> => {
    const url = typeof input === 'string' ? input : input instanceof URL ? input.href : input.url
    const path = new URL(url, location.href).pathname
    if (path.endsWith('/captcha/challenge')) return json(makePuzzle())
    if (path.endsWith('/captcha/verify')) return json(verify(JSON.parse(String(init?.body ?? '{}'))))
    if (path.endsWith('/api/login')) return login(JSON.parse(String(init?.body ?? '{}')))
    return orig(input, init)
  }
}