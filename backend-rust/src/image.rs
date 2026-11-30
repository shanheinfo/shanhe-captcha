//! 挑战图生成：雾化水彩背景、不规则多边形缺口、远处取纹理、碎片软化。
//! 与 backend-go/image.go 同一套画法与安全约束：缺口内不留本地像素。

use crate::rand::Prng;

#[derive(Clone)]
pub struct Img {
    pub w: usize,
    pub h: usize,
    pub pix: Vec<u8>, // NRGBA
}

impl Img {
    pub fn new(w: usize, h: usize) -> Img {
        Img { w, h, pix: vec![0; w * h * 4] }
    }
    #[inline]
    fn at(&self, x: usize, y: usize) -> usize {
        (y * self.w + x) * 4
    }
}

pub struct GenRequest {
    pub width: usize,
    pub height: usize,
    pub piece_size: usize,
    pub decoys: usize,
}

pub struct GenResult {
    pub background: Img,
    pub piece: Img,
    pub target_x: i64,
    pub target_y: i64,
    pub piece_x: i64,
    pub piece_w: usize,
    pub piece_h: usize,
    pub decoys: usize,
}

#[derive(Clone, Copy)]
struct Pt {
    x: f64,
    y: f64,
}

#[derive(Clone, Copy)]
struct Rgb {
    r: u8,
    g: u8,
    b: u8,
}

fn clamp8(v: i64) -> u8 {
    v.clamp(0, 255) as u8
}

fn hsv(h: f64, s: f64, v: f64) -> Rgb {
    let h = ((h % 360.0) + 360.0) % 360.0;
    let s = s.clamp(0.0, 1.0);
    let v = v.clamp(0.0, 1.0);
    let c = v * s;
    let hp = h / 60.0;
    let x = c * (1.0 - ((hp % 2.0) - 1.0).abs());
    let (r, g, b) = match hp as i64 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = v - c;
    Rgb {
        r: clamp8(((r + m) * 255.0) as i64),
        g: clamp8(((g + m) * 255.0) as i64),
        b: clamp8(((b + m) * 255.0) as i64),
    }
}

fn lerp(a: Rgb, b: Rgb, t: f64) -> Rgb {
    let t = t.clamp(0.0, 1.0);
    Rgb {
        r: clamp8((a.r as f64 * (1.0 - t) + b.r as f64 * t) as i64),
        g: clamp8((a.g as f64 * (1.0 - t) + b.g as f64 * t) as i64),
        b: clamp8((a.b as f64 * (1.0 - t) + b.b as f64 * t) as i64),
    }
}

fn blend_at(img: &mut Img, x: i64, y: i64, c: Rgb, ca: u8, a: f64) {
    if a <= 0.0 || x < 0 || y < 0 || x >= img.w as i64 || y >= img.h as i64 {
        return;
    }
    let a = a.min(1.0);
    let i = img.at(x as usize, y as usize);
    let pa = ca as f64 / 255.0 * a;
    let dst_a = img.pix[i + 3] as f64;
    img.pix[i] = clamp8((img.pix[i] as f64 * (1.0 - pa) + c.r as f64 * pa) as i64);
    img.pix[i + 1] = clamp8((img.pix[i + 1] as f64 * (1.0 - pa) + c.g as f64 * pa) as i64);
    img.pix[i + 2] = clamp8((img.pix[i + 2] as f64 * (1.0 - pa) + c.b as f64 * pa) as i64);
    img.pix[i + 3] = clamp8((dst_a * (1.0 - pa) + 255.0 * pa) as i64);
}

fn fill_circle(img: &mut Img, cx: f64, cy: f64, r: f64, c: Rgb, a: f64) {
    let x0 = ((cx - r).floor() as i64).max(0);
    let x1 = ((cx + r).ceil() as i64).min(img.w as i64 - 1);
    let y0 = ((cy - r).floor() as i64).max(0);
    let y1 = ((cy + r).ceil() as i64).min(img.h as i64 - 1);
    for y in y0..=y1 {
        for x in x0..=x1 {
            let d = ((x as f64 + 0.5 - cx).powi(2) + (y as f64 + 0.5 - cy).powi(2)).sqrt();
            let edge = r - d;
            if edge <= -1.0 {
                continue;
            }
            let aa = if edge < 1.0 { edge + 1.0 } else { 1.0 };
            blend_at(img, x, y, c, 255, a * aa);
        }
    }
}

fn draw_line(img: &mut Img, x1: f64, y1: f64, x2: f64, y2: f64, width: f64, c: Rgb, a: f64) {
    let dist = ((x2 - x1).powi(2) + (y2 - y1).powi(2)).sqrt();
    let steps = ((dist * 2.0) as i64).clamp(1, 4000);
    for i in 0..=steps {
        let t = i as f64 / steps as f64;
        fill_circle(img, x1 + (x2 - x1) * t, y1 + (y2 - y1) * t, width / 2.0, c, a);
    }
}

fn smoothstep(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn add_value_noise(img: &mut Img, rnd: &mut Prng, scale: usize, amp: f64) {
    let scale = scale.max(1);
    let gw = img.w / scale + 2;
    let gh = img.h / scale + 2;
    let grid: Vec<f64> = (0..gw * gh).map(|_| rnd.f64() * 2.0 - 1.0).collect();
    for y in 0..img.h {
        let fy = y as f64 / scale as f64;
        let iy = fy as usize;
        let ty = smoothstep(fy - iy as f64);
        for x in 0..img.w {
            let fx = x as f64 / scale as f64;
            let ix = fx as usize;
            let tx = smoothstep(fx - ix as f64);
            let v00 = grid[iy * gw + ix];
            let v10 = grid[iy * gw + ix + 1];
            let v01 = grid[(iy + 1) * gw + ix];
            let v11 = grid[(iy + 1) * gw + ix + 1];
            let top = v00 + (v10 - v00) * tx;
            let bottom = v01 + (v11 - v01) * tx;
            let n = ((top + (bottom - top) * ty) * amp) as i64;
            let i = img.at(x, y);
            img.pix[i] = clamp8(img.pix[i] as i64 + n);
            img.pix[i + 1] = clamp8(img.pix[i + 1] as i64 + n);
            img.pix[i + 2] = clamp8(img.pix[i + 2] as i64 + n);
        }
    }
}

fn lift_dark_pixels(img: &mut Img) {
    const FLOOR: f64 = 62.0;
    for i in (0..img.pix.len()).step_by(4) {
        let r = img.pix[i] as f64;
        let g = img.pix[i + 1] as f64;
        let b = img.pix[i + 2] as f64;
        let lum = 0.299 * r + 0.587 * g + 0.114 * b;
        if lum >= FLOOR {
            continue;
        }
        let f = 0.70 * (FLOOR - lum) / FLOOR;
        img.pix[i] = clamp8((r + (246.0 - r) * f) as i64);
        img.pix[i + 1] = clamp8((g + (244.0 - g) * f) as i64);
        img.pix[i + 2] = clamp8((b + (238.0 - b) * f) as i64);
    }
}

fn paint_background(rnd: &mut Prng, w: usize, h: usize) -> Img {
    let mut img = Img::new(w, h);
    let hue = rnd.f64() * 360.0;
    let c1 = hsv(hue, 0.28 + rnd.f64() * 0.20, 0.97);
    let c2 = hsv((hue + 20.0 + rnd.f64() * 70.0) % 360.0, 0.34 + rnd.f64() * 0.22, 0.72 + rnd.f64() * 0.14);
    let c3 = hsv((hue + 150.0 + rnd.f64() * 90.0) % 360.0, 0.26 + rnd.f64() * 0.20, 0.96);

    let ang = rnd.f64() * std::f64::consts::PI;
    let (dx, dy) = (ang.cos(), ang.sin());
    let mut min_p = f64::INFINITY;
    let mut max_p = f64::NEG_INFINITY;
    for cx in [0.0, w as f64] {
        for cy in [0.0, h as f64] {
            let p = cx * dx + cy * dy;
            min_p = min_p.min(p);
            max_p = max_p.max(p);
        }
    }
    if max_p == min_p {
        max_p = min_p + 1.0;
    }
    let streak = rnd.f64() * w as f64 * 0.5 + w as f64 * 0.25;
    let streaky = rnd.f64() * h as f64 * 0.6 + h as f64 * 0.2;
    let max_r = ((w as f64).powi(2) + (h as f64).powi(2)).sqrt() * 0.75;

    for y in 0..h {
        for x in 0..w {
            let t = (x as f64 * dx + y as f64 * dy - min_p) / (max_p - min_p);
            let mut c = lerp(c1, c2, t);
            let d = ((x as f64 - streak).powi(2) + (y as f64 - streaky).powi(2)).sqrt() / max_r;
            if d < 1.0 {
                c = lerp(c, c3, 0.42 * (1.0 - d) * (1.0 - d));
            }
            c = lerp(c, c3, 0.06 + 0.05 * (x as f64 * 0.05 + y as f64 * 0.03).sin());
            let i = img.at(x, y);
            img.pix[i] = c.r;
            img.pix[i + 1] = c.g;
            img.pix[i + 2] = c.b;
            img.pix[i + 3] = 255;
        }
    }

    for _ in 0..18 + rnd.intn(14) {
        let radius = 8.0 + rnd.f64() * w.min(h) as f64 * 0.42;
        let cx = rnd.f64() * w as f64;
        let cy = rnd.f64() * h as f64;
        let col = hsv((hue + (rnd.f64() - 0.5) * 140.0 + 360.0) % 360.0, 0.26 + rnd.f64() * 0.38, 0.74 + rnd.f64() * 0.24);
        fill_circle(&mut img, cx, cy, radius, col, 0.03 + rnd.f64() * 0.10);
    }
    for _ in 0..4 + rnd.intn(4) {
        let (x1, y1) = (rnd.f64() * w as f64, rnd.f64() * h as f64);
        let (x2, y2) = (rnd.f64() * w as f64, rnd.f64() * h as f64);
        let col = hsv((hue + (rnd.f64() - 0.5) * 60.0 + 360.0) % 360.0, 0.2 + rnd.f64() * 0.3, 0.75 + rnd.f64() * 0.25);
        draw_line(&mut img, x1, y1, x2, y2, 0.8 + rnd.f64() * 1.2, col, 0.03 + rnd.f64() * 0.05);
    }
    for i in (0..img.pix.len()).step_by(4) {
        let n = (rnd.norm() * 2.6) as i64;
        img.pix[i] = clamp8(img.pix[i] as i64 + n);
        img.pix[i + 1] = clamp8(img.pix[i + 1] as i64 + n);
        img.pix[i + 2] = clamp8(img.pix[i + 2] as i64 + n);
    }
    add_value_noise(&mut img, rnd, 18, 9.0);
    add_value_noise(&mut img, rnd, 6, 4.0);

    let (cx, cy) = (w as f64 / 2.0, h as f64 / 2.0);
    let max_d = (cx * cx + cy * cy).sqrt();
    for y in 0..h {
        for x in 0..w {
            let d = ((x as f64 - cx).powi(2) + (y as f64 - cy).powi(2)).sqrt() / max_d;
            let f = 1.0 - 0.16 * d * d;
            let i = img.at(x, y);
            img.pix[i] = clamp8((img.pix[i] as f64 * f) as i64);
            img.pix[i + 1] = clamp8((img.pix[i + 1] as f64 * f) as i64);
            img.pix[i + 2] = clamp8((img.pix[i + 2] as f64 * f) as i64);
        }
    }
    lift_dark_pixels(&mut img);
    img
}

fn polygon_points(w: usize, h: usize, rnd: &mut Prng, n: usize) -> Vec<Pt> {
    let n = n.clamp(3, 12);
    let (cx, cy) = (w as f64 / 2.0, h as f64 / 2.0);
    let base = w.min(h) as f64 / 2.0 - 1.0;
    let start = rnd.f64() * 2.0 * std::f64::consts::PI;
    (0..n)
        .map(|i| {
            let ang = start + 2.0 * std::f64::consts::PI * i as f64 / n as f64 + (rnd.f64() - 0.5) * 0.30;
            let r = if i % 2 == 0 { base * (0.62 + rnd.f64() * 0.38) } else { base * (0.70 + rnd.f64() * 0.24) };
            Pt { x: cx + r * ang.cos(), y: cy + r * ang.sin() }
        })
        .collect()
}

fn perturb_polygon(pts: &[Pt], w: usize, h: usize, rnd: &mut Prng) -> Vec<Pt> {
    let mut out = pts.to_vec();
    if out.is_empty() {
        return out;
    }
    let i = rnd.intn(out.len() as i64) as usize;
    let (cx, cy) = (w as f64 / 2.0, h as f64 / 2.0);
    let (vx, vy) = (out[i].x - cx, out[i].y - cy);
    let d = (vx * vx + vy * vy).sqrt();
    if d < 1.0 {
        return out;
    }
    let delta = 2.0 + rnd.f64() * 3.0;
    out[i].x = (out[i].x - vx / d * delta).clamp(1.0, w as f64 - 1.0);
    out[i].y = (out[i].y - vy / d * delta).clamp(1.0, h as f64 - 1.0);
    out
}

fn point_in_poly(px: f64, py: f64, pts: &[Pt]) -> bool {
    let mut inside = false;
    let n = pts.len();
    let mut j = n - 1;
    for i in 0..n {
        let (xi, yi) = (pts[i].x, pts[i].y);
        let (xj, yj) = (pts[j].x, pts[j].y);
        if (yi > py) != (yj > py) {
            let at = (xj - xi) * (py - yi) / (yj - yi) + xi;
            if px < at {
                inside = !inside;
            }
        }
        j = i;
    }
    inside
}

/// 4x4 超采样覆盖率掩码。
fn raster_polygon(w: usize, h: usize, pts: &[Pt]) -> Vec<u8> {
    const SS: usize = 4;
    let inv = 1.0 / (SS * SS) as f64;
    let mut cov = vec![0u8; w * h];
    for y in 0..h {
        for x in 0..w {
            let mut inside = 0;
            for sy in 0..SS {
                for sx in 0..SS {
                    let px = x as f64 + (sx as f64 + 0.5) / SS as f64;
                    let py = y as f64 + (sy as f64 + 0.5) / SS as f64;
                    if point_in_poly(px, py, pts) {
                        inside += 1;
                    }
                }
            }
            cov[y * w + x] = (inside as f64 * inv * 255.0 + 0.5) as u8;
        }
    }
    cov
}

fn cut_piece(src: &Img, mask: &[u8], tx: i64, ty: i64, pw: usize, ph: usize) -> Img {
    let mut dst = Img::new(pw, ph);
    for y in 0..ph {
        for x in 0..pw {
            let cv = mask[y * pw + x];
            if cv == 0 {
                continue;
            }
            let (sx, sy) = (tx + x as i64, ty + y as i64);
            if sx < 0 || sy < 0 || sx >= src.w as i64 || sy >= src.h as i64 {
                continue;
            }
            let si = src.at(sx as usize, sy as usize);
            let di = dst.at(x, y);
            dst.pix[di] = src.pix[si];
            dst.pix[di + 1] = src.pix[si + 1];
            dst.pix[di + 2] = src.pix[si + 2];
            dst.pix[di + 3] = cv;
        }
    }
    dst
}

/// 亚像素正弦形变 + 3x3 模糊 + 通道色偏 + 噪点，alpha 轮廓不变。
/// 下发的碎片不能直接当模板去背景里匹配。
pub fn soften_piece(img: &Img, rnd: &mut Prng) -> Img {
    let (w, h) = (img.w, img.h);
    let mut pm = vec![0f64; w * h * 4];
    for i in (0..img.pix.len()).step_by(4) {
        let a = img.pix[i + 3] as f64 / 255.0;
        pm[i] = img.pix[i] as f64 * a;
        pm[i + 1] = img.pix[i + 1] as f64 * a;
        pm[i + 2] = img.pix[i + 2] as f64 * a;
        pm[i + 3] = a;
    }
    let at = |x: usize, y: usize| (y * w + x) * 4;
    let sample = |sx: f64, sy: f64| -> [f64; 4] {
        let sx = sx.clamp(0.0, w as f64 - 1.0);
        let sy = sy.clamp(0.0, h as f64 - 1.0);
        let (x0, y0) = (sx as usize, sy as usize);
        let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
        let (tx, ty) = (sx - x0 as f64, sy - y0 as f64);
        let mut out = [0f64; 4];
        for c in 0..4 {
            let top = pm[at(x0, y0) + c] * (1.0 - tx) + pm[at(x1, y0) + c] * tx;
            let bot = pm[at(x0, y1) + c] * (1.0 - tx) + pm[at(x1, y1) + c] * tx;
            out[c] = top * (1.0 - ty) + bot * ty;
        }
        out
    };

    let amp_x = 0.6 + rnd.f64() * 0.6;
    let amp_y = 0.6 + rnd.f64() * 0.6;
    let fx = 2.0 * std::f64::consts::PI / (12 + rnd.intn(24)) as f64;
    let fy = 2.0 * std::f64::consts::PI / (12 + rnd.intn(24)) as f64;
    let px = rnd.f64() * 2.0 * std::f64::consts::PI;
    let py = rnd.f64() * 2.0 * std::f64::consts::PI;
    let kernel = [[1.0, 2.0, 1.0], [2.0, 4.0, 2.0], [1.0, 2.0, 1.0]];
    let gain = [0.88 + rnd.f64() * 0.24, 0.88 + rnd.f64() * 0.24, 0.88 + rnd.f64() * 0.24];
    let off = [rnd.f64() * 16.0 - 8.0, rnd.f64() * 16.0 - 8.0, rnd.f64() * 16.0 - 8.0];

    let mut out = Img::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let i = img.at(x, y);
            if img.pix[i + 3] == 0 {
                continue;
            }
            let mut acc = [0f64; 4];
            for ky in -1i64..=1 {
                for kx in -1i64..=1 {
                    let wt = kernel[(kx + 1) as usize][(ky + 1) as usize];
                    let sx = (x as i64 + kx) as f64 + amp_x * (fy * y as f64 + py).sin();
                    let sy = (y as i64 + ky) as f64 + amp_y * (fx * x as f64 + px).sin();
                    let s = sample(sx, sy);
                    for c in 0..4 {
                        acc[c] += s[c] * wt;
                    }
                }
            }
            let o = out.at(x, y);
            if acc[3] > 1e-3 {
                let n = rnd.norm() * 3.0;
                for c in 0..3 {
                    out.pix[o + c] = clamp8((acc[c] / acc[3] * gain[c] + off[c] + n) as i64);
                }
            }
            out.pix[o + 3] = img.pix[i + 3];
        }
    }
    out
}

#[derive(Clone, Copy)]
struct HoleStyle {
    mode: u8,
    shade: f64,
    tint: [f64; 3],
    rim_mode: u8,
    rim_color: Rgb,
    rim_alpha: f64,
    texture: f64,
    off_x: i64,
    off_y: i64,
}

fn new_hole_style(rnd: &mut Prng) -> HoleStyle {
    let mut st = HoleStyle {
        mode: 0,
        shade: 1.0,
        tint: [0.0; 3],
        rim_mode: 0,
        rim_color: Rgb { r: 245, g: 245, b: 245 },
        rim_alpha: 0.0,
        texture: 0.0,
        off_x: 0,
        off_y: 0,
    };
    if rnd.f64() < 0.45 {
        st.mode = 1;
        st.texture = 0.05 + rnd.f64() * 0.1;
    } else {
        st.shade = 0.46 + rnd.f64() * 0.24;
        st.texture = 0.12 + rnd.f64() * 0.22;
    }
    for t in st.tint.iter_mut() {
        *t = (rnd.f64() - 0.5) * 26.0;
    }
    let r = rnd.f64();
    st.rim_mode = if r < 0.10 { 0 } else if r < 0.60 { 1 } else if r < 0.85 { 2 } else { 3 };
    st.rim_alpha = 0.20 + rnd.f64() * 0.24;
    if st.mode == 1 {
        st.rim_mode = 2;
        st.rim_alpha = 0.34 + rnd.f64() * 0.2;
    }
    match st.rim_mode {
        2 => st.rim_color = Rgb { r: 14, g: 14, b: 18 },
        3 => {
            st.rim_color = Rgb {
                r: (110 + rnd.intn(120)) as u8,
                g: (110 + rnd.intn(120)) as u8,
                b: (110 + rnd.intn(120)) as u8,
            };
            st.rim_alpha *= 0.6;
        }
        _ => {}
    }
    st.off_x = rnd.intn(7) - 3;
    st.off_y = rnd.intn(7) - 3;
    if st.off_x == 0 && st.off_y == 0 {
        st.off_y = 2;
    }
    st
}

fn region_average(src: &Img, x0: i64, y0: i64, w0: usize, h0: usize) -> [f64; 3] {
    let mut sum = [0f64; 3];
    let mut n = 0f64;
    for y in y0..y0 + h0 as i64 {
        if y < 0 || y >= src.h as i64 {
            continue;
        }
        for x in x0..x0 + w0 as i64 {
            if x < 0 || x >= src.w as i64 {
                continue;
            }
            let i = src.at(x as usize, y as usize);
            sum[0] += src.pix[i] as f64;
            sum[1] += src.pix[i + 1] as f64;
            sum[2] += src.pix[i + 2] as f64;
            n += 1.0;
        }
    }
    if n == 0.0 {
        return [128.0; 3];
    }
    [sum[0] / n, sum[1] / n, sum[2] / n]
}

fn distant_sample(rnd: &mut Prng, w: usize, h: usize, tx: i64, ty: i64, pw: usize, ph: usize) -> (i64, i64) {
    let min_dist = pw.max(ph) as i64 + 16;
    for _ in 0..16 {
        let x = rnd.intn((w - pw).max(1) as i64);
        let y = rnd.intn((h - ph).max(1) as i64);
        if (x - tx).abs() >= min_dist || (y - ty).abs() >= min_dist {
            return (x, y);
        }
    }
    ((tx + w as i64 / 2) % (w - pw).max(1) as i64, (ty + h as i64 / 2) % (h - ph).max(1) as i64)
}

fn is_mask_edge(mask: &[u8], x: usize, y: usize, w: usize, h: usize) -> bool {
    if mask[y * w + x] == 0 {
        return false;
    }
    for (dx, dy) in [(1i64, 0i64), (-1, 0), (0, 1), (0, -1)] {
        let (nx, ny) = (x as i64 + dx, y as i64 + dy);
        if nx < 0 || ny < 0 || nx >= w as i64 || ny >= h as i64 {
            return true;
        }
        if mask[ny as usize * w + nx as usize] < 150 {
            return true;
        }
    }
    false
}

fn is_mask_edge_top(mask: &[u8], x: usize, y: usize, w: usize) -> bool {
    if mask[y * w + x] == 0 {
        return false;
    }
    if y == 0 {
        return true;
    }
    mask[(y - 1) * w + x] < 150
}

/// 缺口亮度取本地、纹理从远处取；本地原始像素一点不留。
fn draw_hole_from(img: &mut Img, mask: &[u8], tx: i64, ty: i64, pw: usize, ph: usize, st: HoleStyle, rnd: &mut Prng, src: &Img, sample_x: i64, sample_y: i64) {
    let avg = region_average(src, tx, ty, pw, ph);
    for y in 0..ph {
        for x in 0..pw {
            let cv = mask[y * pw + x];
            if cv < 8 {
                continue;
            }
            let (dx, dy) = (tx + x as i64, ty + y as i64);
            if dx < 0 || dy < 0 || dx >= img.w as i64 || dy >= img.h as i64 {
                continue;
            }
            let mut alpha = cv as f64 / 255.0;
            if cv < 243 {
                alpha += (rnd.f64() - 0.5) * 0.22;
            }
            let alpha = alpha.clamp(0.0, 1.0);
            let sx = (sample_x + x as i64 + st.off_x).clamp(0, src.w as i64 - 1);
            let sy = (sample_y + y as i64 + st.off_y).clamp(0, src.h as i64 - 1);
            let si = src.at(sx as usize, sy as usize);
            let r0 = src.pix[si] as f64;
            let g0 = src.pix[si + 1] as f64;
            let b0 = src.pix[si + 2] as f64;
            if cv < 243 {
                blend_at(img, dx, dy, Rgb { r: r0 as u8, g: g0 as u8, b: b0 as u8 }, 255, 1.0);
            }
            let (r, g, b) = if st.mode == 1 {
                let lum = 0.299 * r0 + 0.587 * g0 + 0.114 * b0;
                let base = lum * 0.90 + 3.0;
                (
                    base * (1.0 - st.texture) + r0 * st.texture + st.tint[0] * 0.35,
                    base * (1.0 - st.texture) + g0 * st.texture + st.tint[1] * 0.35,
                    base * (1.0 - st.texture) + b0 * st.texture + st.tint[2] * 0.35,
                )
            } else {
                (
                    (r0 * st.texture + avg[0] * (1.0 - st.texture)) * st.shade + st.tint[0],
                    (g0 * st.texture + avg[1] * (1.0 - st.texture)) * st.shade + st.tint[1],
                    (b0 * st.texture + avg[2] * (1.0 - st.texture)) * st.shade + st.tint[2],
                )
            };
            blend_at(img, dx, dy, Rgb { r: clamp8(r as i64), g: clamp8(g as i64), b: clamp8(b as i64) }, 255, alpha);
            if st.rim_mode != 0 && is_mask_edge(mask, x, y, pw, ph) {
                let mut a = alpha * st.rim_alpha;
                if st.rim_mode == 1 && !is_mask_edge_top(mask, x, y, pw) {
                    a *= 0.45;
                }
                blend_at(img, dx, dy, st.rim_color, 255, a);
            }
        }
    }
}

fn draw_hole(img: &mut Img, mask: &[u8], tx: i64, ty: i64, pw: usize, ph: usize, st: HoleStyle, rnd: &mut Prng, src: &Img) {
    let (sx, sy) = distant_sample(rnd, img.w, img.h, tx, ty, pw, ph);
    draw_hole_from(img, mask, tx, ty, pw, ph, st, rnd, src, sx, sy);
}

#[derive(Clone, Copy)]
struct Rect {
    x0: i64,
    y0: i64,
    x1: i64,
    y1: i64,
}

impl Rect {
    fn overlaps(&self, o: &Rect) -> bool {
        self.x0 < o.x1 && o.x0 < self.x1 && self.y0 < o.y1 && o.y0 < self.y1
    }
    fn inflate(&self, d: i64) -> Rect {
        Rect { x0: self.x0 - d, y0: self.y0 - d, x1: self.x1 + d, y1: self.y1 + d }
    }
}

fn draw_interference(img: &mut Img, rnd: &mut Prng, holes: &[Rect]) {
    for hole in holes {
        if rnd.f64() < 0.2 {
            continue;
        }
        let y0 = hole.y0 as f64 + rnd.f64() * (hole.y1 - hole.y0) as f64;
        let x0 = hole.x0 as f64 - 10.0 - rnd.f64() * 18.0;
        let x1 = hole.x1 as f64 + 10.0 + rnd.f64() * 18.0;
        let y1 = y0 + (rnd.f64() - 0.5) * 14.0;
        let col = Rgb {
            r: (30 + rnd.intn(200)) as u8,
            g: (30 + rnd.intn(200)) as u8,
            b: (30 + rnd.intn(200)) as u8,
        };
        draw_line(img, x0, y0, x1, y1, 0.7 + rnd.f64() * 1.0, col, 0.05 + rnd.f64() * 0.07);
    }
}

fn random_target_x(rnd: &mut Prng, min_t: i64, max_t: i64) -> i64 {
    let min_t = min_t.min(max_t);
    let span = max_t - min_t;
    min_t + if span > 0 { rnd.intn(span + 1) } else { 0 }
}

fn same_row_target_x(rnd: &mut Prng, w: usize, pw: usize, piece_x: i64, gap: i64, side: u8) -> Option<i64> {
    let mut min_t = piece_x + 60 + pw as i64;
    let mut max_t = w as i64 - pw as i64 - 12;
    if side == 0 {
        min_t = piece_x + 2 * pw as i64 + gap + 8;
    } else {
        max_t = w as i64 - 2 * pw as i64 - gap - 8;
    }
    if min_t > max_t {
        return None;
    }
    Some(random_target_x(rnd, min_t, max_t))
}

fn same_row_decoy_x(w: usize, target_x: i64, target_y: i64, pw: usize, ph: usize, piece_x: i64, gap: i64, side: u8) -> Option<i64> {
    let true_rect = Rect { x0: target_x, y0: target_y, x1: target_x + pw as i64, y1: target_y + ph as i64 };
    let piece_rect = Rect { x0: piece_x, y0: target_y, x1: piece_x + pw as i64, y1: target_y + ph as i64 };
    let try_x = |x: i64| -> Option<i64> {
        if x < 8 || x + pw as i64 + 8 > w as i64 {
            return None;
        }
        let r = Rect { x0: x, y0: target_y, x1: x + pw as i64, y1: target_y + ph as i64 };
        let inf = r.inflate(8);
        if inf.overlaps(&true_rect) || inf.overlaps(&piece_rect) {
            return None;
        }
        Some(x)
    };
    let first = if side == 0 { target_x - pw as i64 - gap } else { target_x + pw as i64 + gap };
    if let Some(x) = try_x(first) {
        return Some(x);
    }
    let second = if side == 0 { target_x + pw as i64 + gap } else { target_x - pw as i64 - gap };
    try_x(second)
}

/// 生成一张挑战图。
pub fn generate(req: &GenRequest, rnd: &mut Prng) -> GenResult {
    let w = req.width.max(200);
    let h = req.height.max(100);
    let mut ps = req.piece_size;
    if ps == 0 || ps > h - 16 {
        ps = h - 16;
    }

    let mut bg = paint_background(rnd, w, h);
    let pristine = bg.clone();

    let mut pw = (ps as i64 + rnd.intn(13) - 6).max(24) as usize;
    if pw > w - 100 {
        pw = w - 100;
    }
    let mut ph = pw;
    if ph > h - 24 {
        ph = h - 24;
        pw = ph;
    }
    let decoys = req.decoys.min(3);

    let piece_x = 10 + rnd.intn(8);
    let mut gap = 0i64;
    let mut same_row_side: i8 = -1;
    if decoys > 0 {
        gap = 18 + rnd.intn(7);
        same_row_side = rnd.intn(2) as i8;
    }
    let mut target_x = 0i64;
    if same_row_side >= 0 {
        if let Some(x) = same_row_target_x(rnd, w, pw, piece_x, gap, same_row_side as u8) {
            target_x = x;
        } else {
            same_row_side = 1 - same_row_side;
            if let Some(x) = same_row_target_x(rnd, w, pw, piece_x, gap, same_row_side as u8) {
                target_x = x;
            } else {
                same_row_side = -1;
            }
        }
    }
    if same_row_side < 0 {
        target_x = random_target_x(rnd, piece_x + 60 + pw as i64, w as i64 - pw as i64 - 12);
    }

    let min_y = 12i64;
    let max_y = (h as i64 - ph as i64 - 12).max(min_y);
    let target_y = min_y + if max_y > min_y { rnd.intn(max_y - min_y + 1) } else { 0 };

    let mask_n = (5 + rnd.intn(4)) as usize;
    let mask_pts = polygon_points(pw, ph, rnd, mask_n);
    let mask = raster_polygon(pw, ph, &mask_pts);
    let piece = cut_piece(&pristine, &mask, target_x, target_y, pw, ph);

    let style = new_hole_style(rnd);
    let (sx, sy) = distant_sample(rnd, w, h, target_x, target_y, pw, ph);
    draw_hole_from(&mut bg, &mask, target_x, target_y, pw, ph, style, rnd, &pristine, sx, sy);
    let true_rect = Rect { x0: target_x, y0: target_y, x1: target_x + pw as i64, y1: target_y + ph as i64 };
    let piece_rect = Rect { x0: piece_x, y0: target_y, x1: piece_x + pw as i64, y1: target_y + ph as i64 };
    let mut holes = vec![true_rect];
    let mut actual_decoys = 0usize;
    let mut remaining = decoys;

    if remaining > 0 && same_row_side >= 0 {
        if let Some(dx) = same_row_decoy_x(w, target_x, target_y, pw, ph, piece_x, gap, same_row_side as u8) {
            let decoy_mask = raster_polygon(pw, ph, &perturb_polygon(&mask_pts, pw, ph, rnd));
            draw_hole(&mut bg, &decoy_mask, dx, target_y, pw, ph, style, rnd, &pristine);
            holes.push(Rect { x0: dx, y0: target_y, x1: dx + pw as i64, y1: target_y + ph as i64 });
            actual_decoys += 1;
            remaining -= 1;
        }
    }
    for _ in 0..remaining {
        let mut placed = None;
        for tries in 0..48 {
            let dx = 12 + rnd.intn((w as i64 - pw as i64 - 24).max(1));
            let dy = 12 + rnd.intn((h as i64 - ph as i64 - 24).max(1));
            let r = Rect { x0: dx, y0: dy, x1: dx + pw as i64, y1: dy + ph as i64 };
            if tries < 32 && !(r.y0 < target_y - 8 || r.y1 > target_y + ph as i64 + 8) {
                continue;
            }
            let inf = r.inflate(8);
            if inf.overlaps(&true_rect) || inf.overlaps(&piece_rect) || holes.iter().any(|h| inf.overlaps(h)) {
                continue;
            }
            placed = Some((dx, dy));
            break;
        }
        if let Some((dx, dy)) = placed {
            let n = (5 + rnd.intn(4)) as usize;
            let decoy_mask = raster_polygon(pw, ph, &polygon_points(pw, ph, rnd, n));
            draw_hole(&mut bg, &decoy_mask, dx, dy, pw, ph, style, rnd, &pristine);
            holes.push(Rect { x0: dx, y0: dy, x1: dx + pw as i64, y1: dy + ph as i64 });
            actual_decoys += 1;
        }
    }
    draw_interference(&mut bg, rnd, &holes);

    GenResult {
        background: bg,
        piece,
        target_x,
        target_y,
        piece_x,
        piece_w: pw,
        piece_h: ph,
        decoys: actual_decoys,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reproducible_and_sane() {
        let req = GenRequest { width: 320, height: 160, piece_size: 48, decoys: 3 };
        let a = generate(&req, &mut Prng::seeded(7));
        let b = generate(&req, &mut Prng::seeded(7));
        assert_eq!(a.background.pix, b.background.pix);
        assert_eq!(a.piece.pix, b.piece.pix);
        assert!(a.target_x > a.piece_x + 40);
        assert!(a.target_x + a.piece_w as i64 <= 320 - 8);
        assert!(a.target_y >= 12 && a.target_y + a.piece_h as i64 <= 160 - 8);
        assert!(a.decoys >= 1 && a.decoys <= 3);
        // 碎片 alpha 轮廓非空。
        assert!(a.piece.pix.iter().skip(3).step_by(4).any(|v| *v > 200));
    }
}