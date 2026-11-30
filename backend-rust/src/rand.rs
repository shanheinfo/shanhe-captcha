//! 随机源：ID 用系统 CSPRNG，画图用可复现的 xoshiro256** 。

use std::sync::Mutex;

#[cfg(unix)]
fn system_random(buf: &mut [u8]) -> std::io::Result<()> {
    use std::io::Read;
    let mut f = std::fs::File::open("/dev/urandom")?;
    f.read_exact(buf)
}

#[cfg(windows)]
fn system_random(buf: &mut [u8]) -> std::io::Result<()> {
    #[link(name = "bcrypt")]
    extern "system" {
        fn BCryptGenRandom(alg: *mut u8, buf: *mut u8, len: u32, flags: u32) -> i32;
    }
    const USE_SYSTEM_PREFERRED_RNG: u32 = 0x00000002;
    let status = unsafe { BCryptGenRandom(std::ptr::null_mut(), buf.as_mut_ptr(), buf.len() as u32, USE_SYSTEM_PREFERRED_RNG) };
    if status == 0 {
        Ok(())
    } else {
        Err(std::io::Error::new(std::io::ErrorKind::Other, "BCryptGenRandom failed"))
    }
}

#[cfg(not(any(unix, windows)))]
fn system_random(buf: &mut [u8]) -> std::io::Result<()> {
    // 其它平台退化为时间混合，仅影响不可预测性强度，文档中已说明。
    let mut seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x9e3779b97f4a7c15);
    for b in buf.iter_mut() {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        *b = (seed >> 33) as u8;
    }
    Ok(())
}

/// 生成 2*n 位十六进制 ID。
pub fn random_id(nbytes: usize) -> Result<String, std::io::Error> {
    let mut b = vec![0u8; nbytes];
    system_random(&mut b)?;
    Ok(crate::sha256::hex(&b))
}

/// xoshiro256**，相同 seed 复现同一张图。
pub struct Prng {
    s: [u64; 4],
    spare: Option<f64>,
}

impl Prng {
    pub fn from_system() -> Prng {
        let mut b = [0u8; 32];
        let _ = system_random(&mut b);
        let mut s = [0u64; 4];
        for i in 0..4 {
            s[i] = u64::from_le_bytes(b[i * 8..i * 8 + 8].try_into().unwrap());
        }
        if s.iter().all(|v| *v == 0) {
            s[0] = 0x9e3779b97f4a7c15;
        }
        Prng { s, spare: None }
    }

    pub fn seeded(seed: u64) -> Prng {
        let mut s = [0u64; 4];
        let mut z = seed;
        for slot in s.iter_mut() {
            z = z.wrapping_add(0x9e3779b97f4a7c15);
            let mut x = z;
            x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
            x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
            *slot = x ^ (x >> 31);
        }
        Prng { s, spare: None }
    }

    pub fn next_u64(&mut self) -> u64 {
        let result = self.s[1]
            .wrapping_mul(5)
            .rotate_left(7)
            .wrapping_mul(9);
        let t = self.s[1] << 17;
        self.s[2] ^= self.s[0];
        self.s[3] ^= self.s[1];
        self.s[1] ^= self.s[2];
        self.s[0] ^= self.s[3];
        self.s[2] ^= t;
        self.s[3] = self.s[3].rotate_left(45);
        result
    }

    /// [0,1) 均匀分布。
    pub fn f64(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64
    }

    /// [0,n) 整数，n<=0 时返回 0。
    pub fn intn(&mut self, n: i64) -> i64 {
        if n <= 0 {
            return 0;
        }
        (self.next_u64() % n as u64) as i64
    }

    /// 标准正态，Box-Muller。
    pub fn norm(&mut self) -> f64 {
        if let Some(v) = self.spare.take() {
            return v;
        }
        let u1 = self.f64().max(1e-12);
        let u2 = self.f64();
        let r = (-2.0 * u1.ln()).sqrt();
        let a = 2.0 * std::f64::consts::PI * u2;
        self.spare = Some(r * a.sin());
        r * a.cos()
    }
}

/// 画图随机源的共享包装。
pub struct SharedPrng(pub Mutex<Prng>);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reproducible() {
        let mut a = Prng::seeded(42);
        let mut b = Prng::seeded(42);
        for _ in 0..100 {
            assert_eq!(a.next_u64(), b.next_u64());
        }
    }

    #[test]
    fn ids_unique() {
        let a = random_id(16).unwrap();
        let b = random_id(16).unwrap();
        assert_eq!(a.len(), 32);
        assert_ne!(a, b);
    }
}