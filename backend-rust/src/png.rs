//! PNG 编码（RGBA8）与 base64。deflate 用固定 Huffman + LZ77，不引第三方库。
//! Go 版背景走 JPEG；Rust 版统一 PNG，体积略大，组件不区分格式。

use std::sync::OnceLock;

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn base64(data: &[u8]) -> String {
    let mut out = String::with_capacity((data.len() + 2) / 3 * 4);
    for chunk in data.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = *chunk.get(1).unwrap_or(&0) as u32;
        let b2 = *chunk.get(2).unwrap_or(&0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(B64[(n >> 18) as usize & 63] as char);
        out.push(B64[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 { B64[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if chunk.len() > 2 { B64[n as usize & 63] as char } else { '=' });
    }
    out
}

fn crc_table() -> &'static [u32; 256] {
    static T: OnceLock<[u32; 256]> = OnceLock::new();
    T.get_or_init(|| {
        let mut t = [0u32; 256];
        for (i, slot) in t.iter_mut().enumerate() {
            let mut c = i as u32;
            for _ in 0..8 {
                c = if c & 1 != 0 { 0xedb88320 ^ (c >> 1) } else { c >> 1 };
            }
            *slot = c;
        }
        t
    })
}

pub fn crc32(data: &[u8]) -> u32 {
    let t = crc_table();
    let mut c = 0xffff_ffffu32;
    for b in data {
        c = t[((c ^ *b as u32) & 0xff) as usize] ^ (c >> 8);
    }
    c ^ 0xffff_ffff
}

pub fn adler32(data: &[u8]) -> u32 {
    let mut a = 1u32;
    let mut b = 0u32;
    for byte in data {
        a = (a + *byte as u32) % 65521;
        b = (b + a) % 65521;
    }
    (b << 16) | a
}

struct BitWriter {
    out: Vec<u8>,
    acc: u32,
    n: u32,
}

impl BitWriter {
    fn new() -> BitWriter {
        BitWriter { out: Vec::new(), acc: 0, n: 0 }
    }
    /// 低位先出，deflate 的 extra bits 与块头用。
    fn bits(&mut self, value: u32, count: u32) {
        self.acc |= value << self.n;
        self.n += count;
        while self.n >= 8 {
            self.out.push((self.acc & 0xff) as u8);
            self.acc >>= 8;
            self.n -= 8;
        }
    }
    /// 高位先出，Huffman 码用。
    fn huff(&mut self, code: u32, count: u32) {
        for i in (0..count).rev() {
            self.bits((code >> i) & 1, 1);
        }
    }
    fn finish(mut self) -> Vec<u8> {
        if self.n > 0 {
            self.out.push((self.acc & 0xff) as u8);
        }
        self.out
    }
}

/// (起始长度, extra 位数, 码字) 表，长度 3..=258。
const LEN_BASE: [u16; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131,
    163, 195, 227, 258,
];
const LEN_EXTRA: [u8; 29] = [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0];
const DIST_BASE: [u16; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
    2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
];
const DIST_EXTRA: [u8; 30] = [0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13];

fn len_code(len: usize) -> (usize, u32, u32) {
    let mut idx = 28;
    for i in 0..29 {
        if len <= LEN_BASE[i] as usize + ((1 << LEN_EXTRA[i]) - 1) && len >= LEN_BASE[i] as usize {
            idx = i;
            break;
        }
    }
    // 258 单独处理：285 号无 extra。
    if len == 258 {
        idx = 28;
    }
    let code = 257 + idx as u32;
    let extra = LEN_EXTRA[idx] as u32;
    let value = (len - LEN_BASE[idx] as usize) as u32;
    (idx, code, value | (extra << 16))
}

fn dist_code(dist: usize) -> (u32, u32, u32) {
    let mut idx = 29;
    for i in 0..30 {
        let span = 1usize << DIST_EXTRA[i];
        if dist >= DIST_BASE[i] as usize && dist < DIST_BASE[i] as usize + span {
            idx = i;
            break;
        }
    }
    let extra = DIST_EXTRA[idx] as u32;
    let value = (dist - DIST_BASE[idx] as usize) as u32;
    (idx as u32, value, extra)
}

fn write_len_dist(w: &mut BitWriter, len: usize, dist: usize) {
    let (_, code, packed) = len_code(len);
    let extra = packed >> 16;
    let value = packed & 0xffff;
    if code <= 279 {
        w.huff(code - 256, 7);
    } else {
        w.huff(0xc0 + (code - 280), 8);
    }
    if extra > 0 {
        w.bits(value, extra);
    }
    let (dcode, dvalue, dextra) = dist_code(dist);
    w.huff(dcode, 5);
    if dextra > 0 {
        w.bits(dvalue, dextra);
    }
}

fn write_lit(w: &mut BitWriter, lit: u8) {
    let v = lit as u32;
    if v <= 143 {
        w.huff(0x30 + v, 8);
    } else {
        w.huff(0x190 + (v - 144), 9);
    }
}

/// 固定 Huffman 单块 deflate。
pub fn deflate(data: &[u8]) -> Vec<u8> {
    let mut w = BitWriter::new();
    w.bits(1, 1); // BFINAL
    w.bits(1, 2); // BTYPE = 固定 Huffman

    const HBITS: usize = 15;
    const HSIZE: usize = 1 << HBITS;
    let mut head = vec![-1i32; HSIZE];
    let mut prev = vec![-1i32; data.len()];
    let hash = |p: usize| -> usize {
        ((data[p] as usize) << 10 ^ (data[p + 1] as usize) << 5 ^ (data[p + 2] as usize)) & (HSIZE - 1)
    };

    let mut pos = 0usize;
    while pos < data.len() {
        let mut best_len = 0usize;
        let mut best_dist = 0usize;
        if pos + 3 <= data.len() {
            let h = hash(pos);
            let mut cand = head[h];
            let mut tries = 0;
            while cand >= 0 && tries < 24 {
                let c = cand as usize;
                let dist = pos - c;
                if dist > 32768 {
                    break;
                }
                let max_len = (data.len() - pos).min(258);
                let mut l = 0usize;
                while l < max_len && data[c + l] == data[pos + l] {
                    l += 1;
                }
                if l > best_len {
                    best_len = l;
                    best_dist = dist;
                    if l == max_len {
                        break;
                    }
                }
                cand = prev[c];
                tries += 1;
            }
        }
        if best_len >= 3 {
            write_len_dist(&mut w, best_len, best_dist);
            for k in 0..best_len {
                let p = pos + k;
                if p + 3 <= data.len() {
                    let h = hash(p);
                    prev[p] = head[h];
                    head[h] = p as i32;
                }
            }
            pos += best_len;
        } else {
            write_lit(&mut w, data[pos]);
            if pos + 3 <= data.len() {
                let h = hash(pos);
                prev[pos] = head[h];
                head[h] = pos as i32;
            }
            pos += 1;
        }
    }
    w.huff(0, 7); // end of block
    w.finish()
}

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let mut crc_input = kind.to_vec();
    crc_input.extend_from_slice(data);
    out.extend_from_slice(&crc32(&crc_input).to_be_bytes());
}

/// RGBA8 PNG，逐行在 None/Sub/Up 里选残差最小的滤波。
pub fn encode_png(rgba: &[u8], w: usize, h: usize) -> Vec<u8> {
    let bpp = 4usize;
    let stride = w * bpp;
    let mut raw = Vec::with_capacity(h * (stride + 1));
    let mut prev = vec![0u8; stride];
    for y in 0..h {
        let row = &rgba[y * stride..(y + 1) * stride];
        let mut best = 0u8;
        let mut best_score = u64::MAX;
        let mut best_buf = Vec::with_capacity(stride);
        for filter in 0u8..3 {
            let mut buf = Vec::with_capacity(stride);
            let mut score = 0u64;
            for x in 0..stride {
                let a = if x >= bpp { row[x - bpp] } else { 0 };
                let b = prev[x];
                let v = match filter {
                    1 => row[x].wrapping_sub(a),
                    2 => row[x].wrapping_sub(b),
                    _ => row[x],
                };
                score += (v as i8).unsigned_abs() as u64;
                buf.push(v);
            }
            if score < best_score {
                best_score = score;
                best = filter;
                best_buf = buf;
            }
        }
        raw.push(best);
        raw.extend_from_slice(&best_buf);
        prev.copy_from_slice(row);
    }

    let mut idat = vec![0x78, 0x01];
    idat.extend_from_slice(&deflate(&raw));
    idat.extend_from_slice(&adler32(&raw).to_be_bytes());

    let mut out = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&(w as u32).to_be_bytes());
    ihdr.extend_from_slice(&(h as u32).to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &ihdr);
    chunk(&mut out, b"IDAT", &idat);
    chunk(&mut out, b"IEND", &[]);
    out
}

pub fn png_data_uri(rgba: &[u8], w: usize, h: usize) -> String {
    format!("data:image/png;base64,{}", base64(&encode_png(rgba, w, h)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checksums() {
        assert_eq!(crc32(b"123456789"), 0xcbf43926);
        assert_eq!(adler32(b"Wikipedia"), 0x11e60398);
    }

    #[test]
    fn base64_vectors() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foob"), "Zm9vYg==");
    }
}