// 浏览器内模拟后端：参数与判定口径对齐 backend-go 的 DefaultConfig，
// 只供 Pages 体验页使用，真实部署请接 Go 后端。
import type { Challenge, VerifyPayload, VerifyResponse } from '../src/types'

const W = 320
const H = 160
const PIECE = 48
const TOL = 4
const TICKET_TTL = 60_000

interface Slot {
  expect: number
  mode: 'puzzle' | 'plain'
  client: string
  born: number
  used: boolean
}

const slots = new Map<string, Slot>()
const tickets = new Map<string, { client: string; born: number }>()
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

function clientOf(init?: RequestInit): string {
  return new Headers(init?.headers).get('X-Captcha-Client') ?? ''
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

function paintBackground(ctx: CanvasRenderingContext2D) {
  const hue = Math.floor(Math.random() * 360)
  const g = ctx.createLinearGradient(0, 0, W, H)
  g.addColorStop(0, `hsl(${hue} 42% 58%)`)
  g.addColorStop(0.55, `hsl(${(hue + 45) % 360} 46% 46%)`)
  g.addColorStop(1, `hsl(${(hue + 90) % 360} 40% 34%)`)
  ctx.fillStyle = g
  ctx.fillRect(0, 0, W, H)
  for (let i = 0; i < 10; i++) {
    const r = 18 + Math.random() * 46
    const rg = ctx.createRadialGradient(0, 0, 0, 0, 0, r)
    rg.addColorStop(0, `hsla(${(hue + i * 36) % 360} 55% ${40 + (i % 4) * 12}% / 0.5)`)
    rg.addColorStop(1, 'hsla(0 0% 0% / 0)')
    ctx.save()
    ctx.translate(Math.random() * W, Math.random() * H)
    ctx.fillStyle = rg
    ctx.beginPath()
    ctx.arc(0, 0, r, 0, Math.PI * 2)
    ctx.fill()
    ctx.restore()
  }
  // 细噪点，接近真实生成图的颗粒感。
  const img = ctx.getImageData(0, 0, W, H)
  const d = img.data
  for (let i = 0; i < d.length; i += 4) {
    const n = (Math.random() - 0.5) * 14
    d[i] += n
    d[i + 1] += n
    d[i + 2] += n
  }
  ctx.putImageData(img, 0, 0)
  const v = ctx.createRadialGradient(W / 2, H / 2, H / 3, W / 2, H / 2, W * 0.75)
  v.addColorStop(0, 'rgba(0,0,0,0)')
  v.addColorStop(1, 'rgba(10,14,20,0.35)')
  ctx.fillStyle = v
  ctx.fillRect(0, 0, W, H)
}

function makePuzzle(client: string): Challenge {
  const bg = document.createElement('canvas')
  bg.width = W
  bg.height = H
  const ctx = bg.getContext('2d')!
  paintBackground(ctx)
  const clean = document.createElement('canvas')
  clean.width = W
  clean.height = H
  clean.getContext('2d')!.drawImage(bg, 0, 0)

  const t = PIECE * 0.2
  const targetX = 80 + Math.floor(Math.random() * (W - PIECE - 100))
  const targetY = 20 + Math.floor(Math.random() * (H - PIECE - 40))
  // 与真实一致：3 个假缺口，第一个与真缺口同排。
  const holes: Array<[number, number]> = [[targetX, targetY]]
  const sameRowX = targetX < W / 2 ? targetX + PIECE + 30 + Math.floor(Math.random() * 40) : targetX - PIECE - 30 - Math.floor(Math.random() * 40)
  holes.push([Math.max(8, Math.min(W - PIECE - 8, sameRowX)), targetY])
  while (holes.length < 4) {
    const x = 8 + Math.floor(Math.random() * (W - PIECE - 16))
    const y = 8 + Math.floor(Math.random() * (H - PIECE - 16))
    if (holes.every(([hx, hy]) => Math.abs(hx - x) > PIECE + 12 || Math.abs(hy - y) > PIECE + 12)) holes.push([x, y])
  }
  for (const [x, y] of holes) {
    puzzlePath(ctx, x, y, PIECE, PIECE)
    ctx.fillStyle = 'rgba(14, 19, 27, 0.82)'
    ctx.fill()
    ctx.strokeStyle = 'rgba(255, 255, 255, 0.28)'
    ctx.lineWidth = 1.2
    ctx.stroke()
  }

  const piece = document.createElement('canvas')
  piece.width = PIECE + 2 * t
  piece.height = PIECE + 2 * t
  const pctx = piece.getContext('2d')!
  puzzlePath(pctx, t, t, PIECE, PIECE)
  pctx.save()
  pctx.clip()
  // 下发碎片带轻微模糊和色偏，不能直接当模板匹配。
  pctx.filter = 'blur(0.6px) saturate(1.12) hue-rotate(6deg)'
  pctx.drawImage(clean, t - targetX, t - targetY)
  pctx.restore()
  puzzlePath(pctx, t, t, PIECE, PIECE)
  pctx.strokeStyle = 'rgba(255, 255, 255, 0.55)'
  pctx.lineWidth = 1.2
  pctx.stroke()

  const id = rid()
  slots.set(id, { expect: targetX + t, mode: 'puzzle', client, born: Date.now(), used: false })
  document.documentElement.dataset.mockTarget = String(targetX)
  log(`GET /captcha/challenge → ${id.slice(0, 8)}（puzzle，3 个假缺口）`)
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
    decoys: 3,
    tolerance: TOL,
    expiresIn: 90,
    pow: { algo: 'sha256', prefix: rid(), bits: 18 },
  }
}

function verify(payload: VerifyPayload, client: string): VerifyResponse {
  const slot = slots.get(payload.id)
  if (!slot || slot.used) return { ok: false, code: 'invalid', retry: false }
  if (Date.now() - slot.born > 90_000) return { ok: false, code: 'expired', retry: false }
  if (slot.client && client !== slot.client) return { ok: false, code: 'client_mismatch', retry: false }
  // 真实默认每张图只允许一次提交。
  slot.used = true
  const trailOk = (payload.trail?.length ?? 0) >= 8
  if (slot.mode === 'puzzle') {
    const hit = Math.abs(payload.x - slot.expect) <= TOL && trailOk
    log(`POST /captcha/verify → x=${Math.round(payload.x)}，${hit ? '命中' : '未命中'}`)
    if (!hit) return { ok: false, code: 'mismatch', retry: false }
    const nextId = rid()
    slots.set(nextId, { expect: 0, mode: 'plain', client, born: Date.now(), used: false })
    return { ok: true, next: 'plain', nextId }
  }
  const done = payload.x >= 95 && trailOk
  log(`POST /captcha/verify → 第二道 x=${Math.round(payload.x)}，${done ? '通过' : '未到末端'}`)
  if (!done) return { ok: false, code: 'mismatch', retry: false }
  const ticket = rid() + rid()
  tickets.set(ticket, { client, born: Date.now() })
  log(`签发一次性票据 ${ticket.slice(0, 12)}…（60 秒有效）`)
  return { ok: true, ticket }
}

function login(body: { ticket?: string }, client: string): Response {
  const rec = tickets.get(body?.ticket ?? '')
  if (!rec) {
    log('POST /api/login → 票据无效或已消费，403')
    return json({ ok: false, code: 'ticket_invalid' }, 403)
  }
  tickets.delete(body.ticket!)
  if (Date.now() - rec.born > TICKET_TTL) {
    log('POST /api/login → 票据过期，403')
    return json({ ok: false, code: 'ticket_expired' }, 403)
  }
  if (rec.client && client !== rec.client) {
    log('POST /api/login → 客户端不一致，403')
    return json({ ok: false, code: 'client_mismatch' }, 403)
  }
  log('POST /api/login → 票据消费成功，返回登录结果')
  return json({ ok: true, user: 'demo', note: '票据已消费，重放无效' })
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
    const client = clientOf(init)
    if (path.endsWith('/captcha/challenge')) return json(makePuzzle(client))
    if (path.endsWith('/captcha/verify')) return json(verify(JSON.parse(String(init?.body ?? '{}')), client))
    if (path.endsWith('/api/login')) return login(JSON.parse(String(init?.body ?? '{}')), client)
    return orig(input, init)
  }
}