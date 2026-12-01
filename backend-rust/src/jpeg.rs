//! 基线 JPEG 编码（JFIF、4:2:0、标准 Huffman 表），与 Go 版背景格式对齐。
//! 碎片仍走 PNG 保留 alpha。

const ZIGZAG: [usize; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20,
    13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59,
    52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];

const Q_LUM: [u8; 64] = [
    16, 11, 10, 16, 24, 40, 51, 61, 12, 12, 14, 19, 26, 58, 60, 55, 14, 13, 16, 24, 40, 57, 69, 56,
    14, 17, 22, 29, 51, 87, 80, 62, 18, 22, 37, 56, 68, 109, 103, 77, 24, 35, 55, 64, 81, 104, 113,
    92, 49, 64, 78, 87, 103, 121, 120, 101, 72, 92, 95, 98, 112, 100, 103, 99,
];

const Q_CHR: [u8; 64] = [
    17, 18, 24, 47, 99, 99, 99, 99, 18, 21, 26, 66, 99, 99, 99, 99, 24, 26, 56, 99, 99, 99, 99, 99,
    47, 66, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99,
    99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99,
];

const DC_LUM_BITS: [u8; 16] = [0, 1, 5, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0];
const DC_LUM_VALS: [u8; 12] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11];
const DC_CHR_BITS: [u8; 16] = [0, 3, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0];
const DC_CHR_VALS: [u8; 12] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11];
const AC_LUM_BITS: [u8; 16] = [0, 2, 1, 3, 3, 2, 4, 3, 5, 5, 4, 4, 0, 0, 1, 0x7d];
const AC_LUM_VALS: [u8; 162] = [
    0x01, 0x02, 0x03, 0x00, 0x04, 0x11, 0x05, 0x12, 0x21, 0x31, 0x41, 0x06, 0x13, 0x51, 0x61, 0x07,
    0x22, 0x71, 0x14, 0x32, 0x81, 0x91, 0xa1, 0x08, 0x23, 0x42, 0xb1, 0xc1, 0x15, 0x52, 0xd1, 0xf0,
    0x24, 0x33, 0x62, 0x72, 0x82, 0x09, 0x0a, 0x16, 0x17, 0x18, 0x19, 0x1a, 0x25, 0x26, 0x27, 0x28,
    0x29, 0x2a, 0x34, 0x35, 0x36, 0x37, 0x38, 0x39, 0x3a, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49,
    0x4a, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5a, 0x63, 0x64, 0x65, 0x66, 0x67, 0x68, 0x69,
    0x6a, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79, 0x7a, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88, 0x89,
    0x8a, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97, 0x98, 0x99, 0x9a, 0xa2, 0xa3, 0xa4, 0xa5, 0xa6, 0xa7,
    0xa8, 0xa9, 0xaa, 0xb2, 0xb3, 0xb4, 0xb5, 0xb6, 0xb7, 0xb8, 0xb9, 0xba, 0xc2, 0xc3, 0xc4, 0xc5,
    0xc6, 0xc7, 0xc8, 0xc9, 0xca, 0xd2, 0xd3, 0xd4, 0xd5, 0xd6, 0xd7, 0xd8, 0xd9, 0xda, 0xe1, 0xe2,
    0xe3, 0xe4, 0xe5, 0xe6, 0xe7, 0xe8, 0xe9, 0xea, 0xf1, 0xf2, 0xf3, 0xf4, 0xf5, 0xf6, 0xf7, 0xf8,
    0xf9, 0xfa,
];
const AC_CHR_BITS: [u8; 16] = [0, 2, 1, 2, 4, 4, 3, 4, 7, 5, 4, 4, 0, 1, 2, 0x77];
const AC_CHR_VALS: [u8; 162] = [
    0x00, 0x01, 0x02, 0x03, 0x11, 0x04, 0x05, 0x21, 0x31, 0x06, 0x12, 0x41, 0x51, 0x07, 0x61, 0x71,
    0x13, 0x22, 0x32, 0x81, 0x08, 0x14, 0x42, 0x91, 0xa1, 0xb1, 0xc1, 0x09, 0x23, 0x33, 0x52, 0xf0,
    0x15, 0x62, 0x72, 0xd1, 0x0a, 0x16, 0x24, 0x34, 0xe1, 0x25, 0xf1, 0x17, 0x18, 0x19, 0x1a, 0x26,
    0x27, 0x28, 0x29, 0x2a, 0x35, 0x36, 0x37, 0x38, 0x39, 0x3a, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48,
    0x49, 0x4a, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5a, 0x63, 0x64, 0x65, 0x66, 0x67, 0x68,
    0x69, 0x6a, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79, 0x7a, 0x82, 0x83, 0x84, 0x85, 0x86, 0x87,
    0x88, 0x89, 0x8a, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97, 0x98, 0x99, 0x9a, 0xa2, 0xa3, 0xa4, 0xa5,
    0xa6, 0xa7, 0xa8, 0xa9, 0xaa, 0xb2, 0xb3, 0xb4, 0xb5, 0xb6, 0xb7, 0xb8, 0xb9, 0xba, 0xc2, 0xc3,
    0xc4, 0xc5, 0xc6, 0xc7, 0xc8, 0xc9, 0xca, 0xd2, 0xd3, 0xd4, 0xd5, 0xd6, 0xd7, 0xd8, 0xd9, 0xda,
    0xe2, 0xe3, 0xe4, 0xe5, 0xe6, 0xe7, 0xe8, 0xe9, 0xea, 0xf2, 0xf3, 0xf4, 0xf5, 0xf6, 0xf7, 0xf8,
    0xf9, 0xfa,
];

struct HuffTable {
    code: [u16; 256],
    size: [u8; 256],
}

fn build_huff(bits: &[u8; 16], vals: &[u8]) -> HuffTable {
    let mut code = [0u16; 256];
    let mut size = [0u8; 256];
    let mut c = 0u16;
    let mut k = 0usize;
    for len in 1..=16u8 {
        for _ in 0..bits[(len - 1) as usize] {
            code[vals[k] as usize] = c;
            size[vals[k] as usize] = len;
            k += 1;
            c += 1;
        }
        c <<= 1;
    }
    HuffTable { code, size }
}

struct BitOut {
    out: Vec<u8>,
    acc: u32,
    n: u32,
}

impl BitOut {
    fn new() -> BitOut {
        BitOut { out: Vec::new(), acc: 0, n: 0 }
    }
    fn bits(&mut self, value: u32, count: u32) {
        if count == 0 {
            return;
        }
        self.acc = (self.acc << count) | (value & ((1 << count) - 1));
        self.n += count;
        while self.n >= 8 {
            self.n -= 8;
            let b = (self.acc >> self.n) as u8;
            self.out.push(b);
            if b == 0xff {
                self.out.push(0);
            }
        }
    }
    fn flush(mut self) -> Vec<u8> {
        if self.n > 0 {
            let b = (self.acc << (8 - self.n)) as u8;
            self.out.push(b);
            if b == 0xff {
                self.out.push(0);
            }
        }
        self.out
    }
}

fn category(v: i32) -> u32 {
    let a = v.abs();
    let mut n = 0;
    let mut x = a;
    while x > 0 {
        n += 1;
        x >>= 1;
    }
    n
}

fn scaled_quant(base: &[u8; 64], quality: u32) -> [u8; 64] {
    let q = quality.clamp(1, 100);
    let scale = if q < 50 { 5000 / q } else { 200 - 2 * q };
    let mut out = [0u8; 64];
    for i in 0..64 {
        let v = (base[i] as u32 * scale + 50) / 100;
        out[i] = v.clamp(1, 255) as u8;
    }
    out
}

fn dct_block(block: &[f64; 64], quant: &[u8; 64]) -> [i32; 64] {
    // 可分离浮点 DCT-II。
    let mut cos = [[0f64; 8]; 8];
    for u in 0..8 {
        for x in 0..8 {
            cos[u][x] = ((2 * x + 1) as f64 * u as f64 * std::f64::consts::PI / 16.0).cos();
        }
    }
    let cu = |u: usize| if u == 0 { std::f64::consts::FRAC_1_SQRT_2 } else { 1.0 };
    let mut tmp = [0f64; 64];
    for y in 0..8 {
        for u in 0..8 {
            let mut s = 0.0;
            for x in 0..8 {
                s += block[y * 8 + x] * cos[u][x];
            }
            tmp[y * 8 + u] = s * cu(u) / 2.0;
        }
    }
    let mut out = [0i32; 64];
    for u in 0..8 {
        for v in 0..8 {
            let mut s = 0.0;
            for y in 0..8 {
                s += tmp[y * 8 + u] * cos[v][y];
            }
            let f = s * cu(v) / 2.0;
            let q = quant[v * 8 + u] as f64;
            out[v * 8 + u] = (f / q).round() as i32;
        }
    }
    out
}

fn encode_block(w: &mut BitOut, coeffs: &[i32; 64], dc_pred: &mut i32, dc: &HuffTable, ac: &HuffTable) {
    let mut zz = [0i32; 64];
    for i in 0..64 {
        zz[i] = coeffs[ZIGZAG[i]];
    }
    let diff = zz[0] - *dc_pred;
    *dc_pred = zz[0];
    let cat = category(diff);
    w.bits(dc.code[cat as usize] as u32, dc.size[cat as usize] as u32);
    if cat > 0 {
        let v = if diff < 0 { diff - 1 } else { diff };
        w.bits(v as u32, cat);
    }
    let mut run = 0u32;
    for i in 1..64 {
        let v = zz[i];
        if v == 0 {
            run += 1;
            continue;
        }
        while run >= 16 {
            w.bits(ac.code[0xf0] as u32, ac.size[0xf0] as u32);
            run -= 16;
        }
        let cat = category(v);
        let sym = (run << 4) | cat;
        w.bits(ac.code[sym as usize] as u32, ac.size[sym as usize] as u32);
        let vv = if v < 0 { v - 1 } else { v };
        w.bits(vv as u32, cat);
        run = 0;
    }
    if run > 0 {
        w.bits(ac.code[0] as u32, ac.size[0] as u32);
    }
}

fn marker(out: &mut Vec<u8>, m: u8, payload: &[u8]) {
    out.push(0xff);
    out.push(m);
    if !payload.is_empty() {
        out.extend_from_slice(&((payload.len() + 2) as u16).to_be_bytes());
        out.extend_from_slice(payload);
    }
}

fn dht_payload(class_id: u8, bits: &[u8; 16], vals: &[u8]) -> Vec<u8> {
    let mut p = vec![class_id];
    p.extend_from_slice(bits);
    p.extend_from_slice(vals);
    p
}

/// RGBA8 → 基线 JPEG，quality 1-100。
pub fn encode_jpeg(rgba: &[u8], w: usize, h: usize, quality: u32) -> Vec<u8> {
    let cw = (w + 1) / 2;
    let ch = (h + 1) / 2;
    let mut y = vec![0f64; w * h];
    let mut cb = vec![0f64; cw * ch];
    let mut cr = vec![0f64; cw * ch];
    for yy in 0..h {
        for xx in 0..w {
            let i = (yy * w + xx) * 4;
            let r = rgba[i] as f64;
            let g = rgba[i + 1] as f64;
            let b = rgba[i + 2] as f64;
            y[yy * w + xx] = 0.299 * r + 0.587 * g + 0.114 * b;
            let cx = xx / 2;
            let cy = yy / 2;
            let ci = cy * cw + cx;
            cb[ci] += (-0.168736 * r - 0.331264 * g + 0.5 * b) / 4.0;
            cr[ci] += (0.5 * r - 0.418688 * g - 0.081312 * b) / 4.0;
        }
    }
    // 边缘不足 2x2 时按实际像素数平均。
    for cy in 0..ch {
        for cx in 0..cw {
            let n = ((h - cy * 2).min(2) * (w - cx * 2).min(2)) as f64;
            let ci = cy * cw + cx;
            cb[ci] = cb[ci] * 4.0 / n + 128.0;
            cr[ci] = cr[ci] * 4.0 / n + 128.0;
        }
    }

    let ql = scaled_quant(&Q_LUM, quality);
    let qc = scaled_quant(&Q_CHR, quality);
    let dc_l = build_huff(&DC_LUM_BITS, &DC_LUM_VALS);
    let dc_c = build_huff(&DC_CHR_BITS, &DC_CHR_VALS);
    let ac_l = build_huff(&AC_LUM_BITS, &AC_LUM_VALS);
    let ac_c = build_huff(&AC_CHR_BITS, &AC_CHR_VALS);

    let mut out = vec![0xff, 0xd8];
    marker(&mut out, 0xe0, b"JFIF\0\x01\x01\0\0\x01\0\x01\0\0");
    // DQT  payload 必须按 zigzag 序存放，解码端按同一序还原自然序。
    let mut dqt = vec![0u8];
    for i in 0..64 {
        dqt.push(ql[ZIGZAG[i]]);
    }
    marker(&mut out, 0xdb, &dqt);
    let mut dqt = vec![1u8];
    for i in 0..64 {
        dqt.push(qc[ZIGZAG[i]]);
    }
    marker(&mut out, 0xdb, &dqt);
    let sof = vec![
        8,
        (h as u16 >> 8) as u8,
        h as u8,
        (w as u16 >> 8) as u8,
        w as u8,
        3,
        1, 0x22, 0,
        2, 0x11, 1,
        3, 0x11, 1,
    ];
    marker(&mut out, 0xc0, &sof);
    marker(&mut out, 0xc4, &dht_payload(0x00, &DC_LUM_BITS, &DC_LUM_VALS));
    marker(&mut out, 0xc4, &dht_payload(0x10, &AC_LUM_BITS, &AC_LUM_VALS));
    marker(&mut out, 0xc4, &dht_payload(0x01, &DC_CHR_BITS, &DC_CHR_VALS));
    marker(&mut out, 0xc4, &dht_payload(0x11, &AC_CHR_BITS, &AC_CHR_VALS));
    marker(&mut out, 0xda, &[3, 1, 0x00, 2, 0x11, 3, 0x11, 0, 63, 0]);

    let mut bw = BitOut::new();
    let mut dc_y = 0i32;
    let mut dc_cb = 0i32;
    let mut dc_cr = 0i32;
    let mcus_x = (w + 15) / 16;
    let mcus_y = (h + 15) / 16;
    let mut block = [0f64; 64];
    for my in 0..mcus_y {
        for mx in 0..mcus_x {
            for by in 0..2 {
                for bx in 0..2 {
                    for yy in 0..8 {
                        for xx in 0..8 {
                            let sx = (mx * 16 + bx * 8 + xx).min(w - 1);
                            let sy = (my * 16 + by * 8 + yy).min(h - 1);
                            block[yy * 8 + xx] = y[sy * w + sx] - 128.0;
                        }
                    }
                    let coeffs = dct_block(&block, &ql);
                    encode_block(&mut bw, &coeffs, &mut dc_y, &dc_l, &ac_l);
                }
            }
            for plane in 0..2 {
                for yy in 0..8 {
                    for xx in 0..8 {
                        let sx = (mx * 8 + xx).min(cw - 1);
                        let sy = (my * 8 + yy).min(ch - 1);
                        let src = if plane == 0 { &cb } else { &cr };
                        block[yy * 8 + xx] = src[sy * cw + sx] - 128.0;
                    }
                }
                let coeffs = dct_block(&block, &qc);
                let pred = if plane == 0 { &mut dc_cb } else { &mut dc_cr };
                encode_block(&mut bw, &coeffs, pred, &dc_c, &ac_c);
            }
        }
    }
    out.extend_from_slice(&bw.flush());
    out.extend_from_slice(&[0xff, 0xd9]);
    out
}

pub fn jpeg_data_uri(rgba: &[u8], w: usize, h: usize, quality: u32) -> String {
    format!("data:image/jpeg;base64,{}", crate::png::base64(&encode_jpeg(rgba, w, h, quality)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dqt_in_zigzag_order() {
        let mut rgba = vec![0u8; 16 * 16 * 4];
        for i in (0..rgba.len()).step_by(4) {
            rgba[i] = 120;
            rgba[i + 1] = 90;
            rgba[i + 2] = 160;
            rgba[i + 3] = 255;
        }
        let jpg = encode_jpeg(&rgba, 16, 16, 82);
        let pos = jpg.windows(2).position(|w| w == [0xff, 0xdb]).expect("DQT marker");
        let len = u16::from_be_bytes([jpg[pos + 2], jpg[pos + 3]]) as usize;
        let payload = &jpg[pos + 4..pos + 2 + len];
        assert_eq!(payload[0], 0);
        let ql = scaled_quant(&Q_LUM, 82);
        for i in 0..64 {
            assert_eq!(payload[1 + i], ql[ZIGZAG[i]], "DQT 必须按 zigzag 序写入");
        }
    }

    #[test]
    fn encodes_small() {
        let w = 64;
        let h = 48;
        let mut rgba = vec![0u8; w * h * 4];
        for y in 0..h {
            for x in 0..w {
                let i = (y * w + x) * 4;
                rgba[i] = (x * 4) as u8;
                rgba[i + 1] = (y * 5) as u8;
                rgba[i + 2] = 128;
                rgba[i + 3] = 255;
            }
        }
        let jpg = encode_jpeg(&rgba, w, h, 82);
        assert_eq!(&jpg[..2], &[0xff, 0xd8]);
        assert_eq!(&jpg[jpg.len() - 2..], &[0xff, 0xd9]);
        std::fs::write("/tmp/shc-rust-test.jpg", &jpg).unwrap();
    }
}