//! HMAC-SHA256 · PBKDF2 · scrypt(RFC 7914) — 파이썬 `hashlib.scrypt(n=2**14, r=8, p=1, dklen=32)` · `hmac` 와 같은 값.
//! 이미 쓰는 `sha2` 위에 손으로(새 암호 상자를 들이지 않는다 — 대시보드 gn-server 와 같은 방법).

use sha2::{Digest, Sha256};

pub fn sha256_hex(b: &[u8]) -> String {
    Sha256::digest(b)
        .iter()
        .map(|x| format!("{x:02x}"))
        .collect()
}

pub fn hmac_sha256(key: &[u8], msg: &[u8]) -> [u8; 32] {
    let mut k = [0u8; 64];
    if key.len() > 64 {
        k[..32].copy_from_slice(&Sha256::digest(key));
    } else {
        k[..key.len()].copy_from_slice(key);
    }
    let mut inner = Sha256::new();
    inner.update(k.map(|b| b ^ 0x36));
    inner.update(msg);
    let mut outer = Sha256::new();
    outer.update(k.map(|b| b ^ 0x5c));
    outer.update(inner.finalize());
    outer.finalize().into()
}

/// PBKDF2-HMAC-SHA256, 반복 `iters`
pub fn pbkdf2(pw: &[u8], salt: &[u8], iters: u32, out: &mut [u8]) {
    for (i, chunk) in out.chunks_mut(32).enumerate() {
        let mut s = salt.to_vec();
        s.extend_from_slice(&(i as u32 + 1).to_be_bytes());
        let mut u = hmac_sha256(pw, &s);
        let mut t = u;
        for _ in 1..iters {
            u = hmac_sha256(pw, &u);
            for (a, b) in t.iter_mut().zip(u.iter()) {
                *a ^= b;
            }
        }
        chunk.copy_from_slice(&t[..chunk.len()]);
    }
}

fn salsa20_8(b: &mut [u32; 16]) {
    let mut x = *b;
    let r = |a: u32, n: u32| a.rotate_left(n);
    for _ in 0..4 {
        x[4] ^= r(x[0].wrapping_add(x[12]), 7);
        x[8] ^= r(x[4].wrapping_add(x[0]), 9);
        x[12] ^= r(x[8].wrapping_add(x[4]), 13);
        x[0] ^= r(x[12].wrapping_add(x[8]), 18);
        x[9] ^= r(x[5].wrapping_add(x[1]), 7);
        x[13] ^= r(x[9].wrapping_add(x[5]), 9);
        x[1] ^= r(x[13].wrapping_add(x[9]), 13);
        x[5] ^= r(x[1].wrapping_add(x[13]), 18);
        x[14] ^= r(x[10].wrapping_add(x[6]), 7);
        x[2] ^= r(x[14].wrapping_add(x[10]), 9);
        x[6] ^= r(x[2].wrapping_add(x[14]), 13);
        x[10] ^= r(x[6].wrapping_add(x[2]), 18);
        x[3] ^= r(x[15].wrapping_add(x[11]), 7);
        x[7] ^= r(x[3].wrapping_add(x[15]), 9);
        x[11] ^= r(x[7].wrapping_add(x[3]), 13);
        x[15] ^= r(x[11].wrapping_add(x[7]), 18);
        x[1] ^= r(x[0].wrapping_add(x[3]), 7);
        x[2] ^= r(x[1].wrapping_add(x[0]), 9);
        x[3] ^= r(x[2].wrapping_add(x[1]), 13);
        x[0] ^= r(x[3].wrapping_add(x[2]), 18);
        x[6] ^= r(x[5].wrapping_add(x[4]), 7);
        x[7] ^= r(x[6].wrapping_add(x[5]), 9);
        x[4] ^= r(x[7].wrapping_add(x[6]), 13);
        x[5] ^= r(x[4].wrapping_add(x[7]), 18);
        x[11] ^= r(x[10].wrapping_add(x[9]), 7);
        x[8] ^= r(x[11].wrapping_add(x[10]), 9);
        x[9] ^= r(x[8].wrapping_add(x[11]), 13);
        x[10] ^= r(x[9].wrapping_add(x[8]), 18);
        x[12] ^= r(x[15].wrapping_add(x[14]), 7);
        x[13] ^= r(x[12].wrapping_add(x[15]), 9);
        x[14] ^= r(x[13].wrapping_add(x[12]), 13);
        x[15] ^= r(x[14].wrapping_add(x[13]), 18);
    }
    for (a, b) in b.iter_mut().zip(x.iter()) {
        *a = a.wrapping_add(*b);
    }
}

/// BlockMix(Salsa20/8) — b: 2r 개의 16-워드 블록
fn block_mix(b: &[u32], r: usize) -> Vec<u32> {
    let mut x: [u32; 16] = b[(2 * r - 1) * 16..2 * r * 16]
        .try_into()
        .unwrap_or([0; 16]);
    let mut y = vec![0u32; 32 * r];
    for i in 0..2 * r {
        for (k, v) in x.iter_mut().enumerate() {
            *v ^= b[i * 16 + k];
        }
        salsa20_8(&mut x);
        let at = if i % 2 == 0 {
            (i / 2) * 16
        } else {
            (r + i / 2) * 16
        };
        y[at..at + 16].copy_from_slice(&x);
    }
    y
}

fn ro_mix(block: &mut [u8], n: usize, r: usize) {
    let words = 32 * r;
    let mut x: Vec<u32> = block
        .chunks(4)
        .map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]))
        .collect();
    let mut v = Vec::with_capacity(n * words);
    for _ in 0..n {
        v.extend_from_slice(&x);
        x = block_mix(&x, r);
    }
    for _ in 0..n {
        let j = (x[(2 * r - 1) * 16] as usize) & (n - 1);
        for (k, xv) in x.iter_mut().enumerate() {
            *xv ^= v[j * words + k];
        }
        x = block_mix(&x, r);
    }
    for (c, w) in block.chunks_mut(4).zip(x.iter()) {
        c.copy_from_slice(&w.to_le_bytes());
    }
}

/// scrypt(pw, salt, N, r, p, dklen) — N 은 2의 거듭제곱
pub fn scrypt(pw: &[u8], salt: &[u8], n: usize, r: usize, p: usize, dklen: usize) -> Vec<u8> {
    let mut b = vec![0u8; p * 128 * r];
    pbkdf2(pw, salt, 1, &mut b);
    for chunk in b.chunks_mut(128 * r) {
        ro_mix(chunk, n, r);
    }
    let mut out = vec![0u8; dklen];
    pbkdf2(pw, &b, 1, &mut out);
    out
}

/// 시간이 일정한 견주기
pub fn same(a: &[u8], b: &[u8]) -> bool {
    crate::auth::same(a, b)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(b: &[u8]) -> String {
        b.iter().map(|x| format!("{x:02x}")).collect()
    }

    #[test]
    fn rfc7914_vectors() {
        assert_eq!(
            hex(&scrypt(b"", b"", 16, 1, 1, 64)),
            "77d6576238657b203b19ca42c18a0497f16b4844e3074ae8dfdffa3fede21442fcd0069ded0948f8326a753a0fc81f17e8d3e0fb2e0d3628cf35e20c38d18906"
        );
        assert_eq!(
            hex(&scrypt(b"password", b"NaCl", 1024, 8, 16, 64)),
            "fdbabe1c9d3472007856e7190d01e9fe7c6ad7cbc8237830e77376634b3731622eaf30d92e22a3886ff109279d9830dac727afb94a83ee6d8360cbdfa2cc0640"
        );
    }

    #[test]
    fn hmac_vector() {
        // RFC 4231 시험 2
        assert_eq!(
            hex(&hmac_sha256(b"Jefe", b"what do ya want for nothing?")),
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );
    }
}
