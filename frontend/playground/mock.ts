// 浏览器内模拟后端：参数与判定口径对齐 backend-go 的 DefaultConfig，
// 画面风格对照真实生成器：雾化水彩背景、不规则圆角多边形缺口、半透明灰罩。
// 只供 Pages 体验页使用，真实部署请接 Go 后端。
import type { Challenge, VerifyPayload, VerifyResponse } from '../src/types'

const W = 320
const H = 160
const PIECE = 48
const TOL = 4
const TICKET_TTL = 60_000
const M = 4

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

type Pt = [number, number]

function blobVerts(w: number, h: number): Pt[] {
  const n = 6 + Math.floor(Math.random() * 3)
  const pts: Pt[] = []
  for (let i = 0; i < n; i++) {
    const a = (Math.PI * 2 * i) / n + Math.random() * 0.3
    const r = 0.78 + Math.random() * 0.26
    pts.push([w / 2 + Math.cos(a) * (w / 2) * r, h / 2 + Math.sin(a) * (h / 2) * r])
  }
  return pts
}

function traceBlob(ctx: CanvasRenderingContext2D, pts: Pt[], x: number, y: number) {
  const mid = (a: Pt, b: Pt): Pt => [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2]
  const p = pts.map(([px, py]) => [px + x, py + y] as Pt)
  ctx.beginPath()
  const start = mid(p[p.length - 1], p[0])
  ctx.moveTo(start[0], start[1])
  for (let i = 0; i < p.length; i++) {
    const m = mid(p[i], p[(i + 1) % p.length])
    ctx.quadraticCurveTo(p[i][0], p[i][1], m[0], m[1])
  }
  ctx.closePath()
}

function bounds(pts: Pt[]) {
  const xs = pts.map((p) => p[0])
  const ys = pts.map((p) => p[1])
  return { minX: Math.min(...xs), minY: Math.min(...ys), maxX: Math.max(...xs), maxY: Math.max(...ys) }
}

function paintBackground(ctx: CanvasRenderingContext2D) {
  const hue = Math.floor(Math.random() * 360)
  ctx.fillStyle = `hsl(${hue} 30% 66%)`
  ctx.fillRect(0, 0, W, H)
  ctx.save()
  ctx.filter = 'blur(7px)'
  for (let i = 0; i < 9; i++) {
    const r = 34 + Math.random() * 60
    const rg = ctx.createRadialGradient(0, 0, 0, 0, 0, r)
    rg.addColorStop(0, `hsla(${(hue + (i % 3) * 40 - 40 + 360) % 360} 34% ${52 + (i % 4) * 9}% / 0.55)`)
    rg.addColorStop(1, 'hsla(0 0% 0% / 0)')
    ctx.save()
    ctx.translate(Math.random() * W, Math.random() * H)
    ctx.fillStyle = rg
    ctx.beginPath()
    ctx.arc(0, 0, r, 0, Math.PI * 2)
    ctx.fill()
    ctx.restore()
  }
  ctx.restore()
  const img = ctx.getImageData(0, 0, W, H)
  const d = img.data
  for (let i = 0; i < d.length; i += 4) {
    const n = (Math.random() - 0.5) * 10
    d[i] += n
    d[i + 1] += n
    d[i + 2] += n
  }
  ctx.putImageData(img, 0, 0)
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

  const targetX = 80 + Math.floor(Math.random() * (W - PIECE - 100))
  const targetY = 20 + Math.floor(Math.random() * (H - PIECE - 40))
  const targetVerts = blobVerts(PIECE, PIECE)
  // 与真实一致：3 个假缺口，第一个与真缺口同排。
  const holes: Array<{ x: number; y: number; pts: Pt[] }> = [{ x: targetX, y: targetY, pts: targetVerts }]
  const sameRowX = targetX < W / 2 ? targetX + PIECE + 26 + Math.floor(Math.random() * 36) : targetX - PIECE - 26 - Math.floor(Math.random() * 36)
  holes.push({ x: Math.max(8, Math.min(W - PIECE - 8, sameRowX)), y: targetY, pts: blobVerts(PIECE, PIECE) })
  while (holes.length < 4) {
    const x = 8 + Math.floor(Math.random() * (W - PIECE - 16))
    const y = 8 + Math.floor(Math.random() * (H - PIECE - 16))
    if (holes.every((h) => Math.abs(h.x - x) > PIECE + 10 || Math.abs(h.y - y) > PIECE + 10)) {
      holes.push({ x, y, pts: blobVerts(PIECE, PIECE) })
    }
  }
  for (const h of holes) {
    traceBlob(ctx, h.pts, h.x, h.y)
    ctx.fillStyle = 'rgba(122, 117, 108, 0.62)'
    ctx.fill()
    ctx.strokeStyle = 'rgba(58, 58, 58, 0.35)'
    ctx.lineWidth = 1
    ctx.stroke()
  }
  // 真实图上的细划痕。
  for (let i = 0; i < 3; i++) {
    const h = holes[Math.floor(Math.random() * holes.length)]
    const a = Math.random() * Math.PI
    const len = 40 + Math.random() * 50
    const cx = h.x + PIECE / 2
    const cy = h.y + PIECE / 2
    ctx.strokeStyle = `hsla(${Math.floor(Math.random() * 360)} 60% 55% / 0.55)`
    ctx.lineWidth = 1
    ctx.beginPath()
    ctx.moveTo(cx - Math.cos(a) * len / 2, cy - Math.sin(a) * len / 2)
    ctx.lineTo(cx + Math.cos(a) * len / 2, cy + Math.sin(a) * len / 2)
    ctx.stroke()
  }

  const b = bounds(targetVerts)
  const piece = document.createElement('canvas')
  piece.width = Math.ceil(b.maxX - b.minX) + 2 * M
  piece.height = Math.ceil(b.maxY - b.minY) + 2 * M
  const pctx = piece.getContext('2d')!
  traceBlob(pctx, targetVerts, M - b.minX, M - b.minY)
  pctx.save()
  pctx.clip()
  pctx.filter = 'blur(0.7px) saturate(0.85) brightness(1.06)'
  pctx.drawImage(clean, M - b.minX - targetX, M - b.minY - targetY)
  pctx.filter = 'none'
  pctx.fillStyle = 'rgba(255, 255, 255, 0.18)'
  pctx.fillRect(0, 0, piece.width, piece.height)
  pctx.restore()
  traceBlob(pctx, targetVerts, M - b.minX, M - b.minY)
  pctx.strokeStyle = 'rgba(70, 70, 70, 0.3)'
  pctx.lineWidth = 1
  pctx.stroke()

  const id = rid()
  slots.set(id, { expect: targetX, mode: 'puzzle', client, born: Date.now(), used: false })
  document.documentElement.dataset.mockTarget = String(targetX)
  log(`GET /captcha/challenge → ${id.slice(0, 8)}（puzzle，3 个假缺口）`)
  return {
    id,
    mode: 'puzzle',
    background: bg.toDataURL('image/jpeg', 0.9),
    piece: piece.toDataURL('image/png'),
    width: W,
    height: H,
    pieceX: -M,
    pieceY: targetY - M,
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