//! 작은 zip 읽기 · 쓰기 — 위키 묶음(.md 만)용. 이미 쓰는 `flate2`(deflate) 위에 손으로(zip 상자를 들이지 않는다).
//!
//! 읽기: 끝의 중앙 목록(EOCD → central directory)으로 항목을 찾는다 — 저장(0) · deflate(8) 만. 암호 · zip64 는 받지 않는다.
//! 쓰기: deflate(9) 로, 이름은 UTF-8 표지(비트 11)를 켠다.

use std::io::{Read, Write};

#[derive(Debug, Clone)]
pub struct Entry {
    pub name: String,
    pub size: u64,
    method: u16,
    csize: u64,
    local: u64,
    crc: u32,
}

impl Entry {
    pub fn is_dir(&self) -> bool {
        self.name.ends_with('/')
    }
}

fn u16_at(b: &[u8], i: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(i..i + 2)?.try_into().ok()?))
}
fn u32_at(b: &[u8], i: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?))
}

/// 중앙 목록 → 항목들. zip 이 아니면 Err
pub fn entries(b: &[u8]) -> Result<Vec<Entry>, String> {
    let bad = || "zip 이 아닙니다".to_string();
    let start = b.len().saturating_sub(22 + 65535);
    let eocd = (start..b.len().saturating_sub(21))
        .rev()
        .find(|&i| b[i..].starts_with(b"PK\x05\x06"))
        .ok_or_else(bad)?;
    let n = u16_at(b, eocd + 10).ok_or_else(bad)? as usize;
    let mut at = u32_at(b, eocd + 16).ok_or_else(bad)? as usize;
    let mut out = Vec::with_capacity(n);
    for _ in 0..n {
        if !b.get(at..).is_some_and(|s| s.starts_with(b"PK\x01\x02")) {
            return Err(bad());
        }
        let flags = u16_at(b, at + 8).ok_or_else(bad)?;
        if flags & 1 != 0 {
            return Err("암호 걸린 zip 은 받지 않습니다".into());
        }
        let method = u16_at(b, at + 10).ok_or_else(bad)?;
        let crc = u32_at(b, at + 16).ok_or_else(bad)?;
        let csize = u32_at(b, at + 20).ok_or_else(bad)? as u64;
        let size = u32_at(b, at + 24).ok_or_else(bad)? as u64;
        let (nl, el, cl) = (
            u16_at(b, at + 28).ok_or_else(bad)? as usize,
            u16_at(b, at + 30).ok_or_else(bad)? as usize,
            u16_at(b, at + 32).ok_or_else(bad)? as usize,
        );
        let local = u32_at(b, at + 42).ok_or_else(bad)? as u64;
        let raw = b.get(at + 46..at + 46 + nl).ok_or_else(bad)?;
        let name = if flags & 0x800 != 0 {
            String::from_utf8(raw.to_vec()).map_err(|_| bad())?
        } else {
            String::from_utf8(raw.to_vec())
                .unwrap_or_else(|_| raw.iter().map(|&c| c as char).collect())
        };
        if size == 0xffff_ffff || csize == 0xffff_ffff {
            return Err("zip64 는 받지 않습니다".into());
        }
        out.push(Entry {
            name,
            size,
            method,
            csize,
            local,
            crc,
        });
        at += 46 + nl + el + cl;
    }
    Ok(out)
}

/// 항목 하나 풀기 — 크기 · CRC 가 맞아야 한다(넘치면 멈춘다)
pub fn read(b: &[u8], e: &Entry) -> Result<Vec<u8>, String> {
    let bad = || {
        format!(
            "크기가 맞지 않습니다: {}",
            e.name.chars().take(80).collect::<String>()
        )
    };
    let l = e.local as usize;
    if !b.get(l..).is_some_and(|s| s.starts_with(b"PK\x03\x04")) {
        return Err(bad());
    }
    let (nl, el) = (
        u16_at(b, l + 26).ok_or_else(bad)? as usize,
        u16_at(b, l + 28).ok_or_else(bad)? as usize,
    );
    let d0 = l + 30 + nl + el;
    let comp = b.get(d0..d0 + e.csize as usize).ok_or_else(bad)?;
    let data = match e.method {
        0 => comp.to_vec(),
        8 => {
            let mut out = vec![];
            flate2::read::DeflateDecoder::new(comp)
                .take(e.size + 1)
                .read_to_end(&mut out)
                .map_err(|_| bad())?;
            out
        }
        _ => {
            return Err(format!(
                "받을 수 없는 압축 방식: {}",
                e.name.chars().take(80).collect::<String>()
            ));
        }
    };
    if data.len() as u64 != e.size || crc32(&data) != e.crc {
        return Err(bad());
    }
    Ok(data)
}

pub fn crc32(b: &[u8]) -> u32 {
    let mut c = 0xffff_ffffu32;
    for &x in b {
        c ^= x as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 {
                (c >> 1) ^ 0xedb8_8320
            } else {
                c >> 1
            };
        }
    }
    !c
}

/// (이름, 내용)들 → zip 바이트(deflate)
pub fn write(files: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut out: Vec<u8> = vec![];
    let mut central: Vec<u8> = vec![];
    for (name, data) in files {
        let mut enc = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::best());
        let _ = enc.write_all(data);
        let comp = enc.finish().unwrap_or_default();
        let crc = crc32(data);
        let off = out.len() as u32;
        let nb = name.as_bytes();
        let head = |sig: &[u8], central: bool| {
            let mut h = sig.to_vec();
            if central {
                h.extend(20u16.to_le_bytes()); // 만든 판
            }
            h.extend(20u16.to_le_bytes());
            h.extend(0x800u16.to_le_bytes()); // UTF-8 이름
            h.extend(8u16.to_le_bytes());
            h.extend([0u8; 4]); // 시각
            h.extend(crc.to_le_bytes());
            h.extend((comp.len() as u32).to_le_bytes());
            h.extend((data.len() as u32).to_le_bytes());
            h.extend((nb.len() as u16).to_le_bytes());
            h.extend(0u16.to_le_bytes());
            h
        };
        out.extend(head(b"PK\x03\x04", false));
        out.extend(nb);
        out.extend(&comp);
        central.extend(head(b"PK\x01\x02", true));
        central.extend([0u8; 10]); // 주석 길이 · 디스크 · 속성 둘(2 + 2 + 2 + 4)
        central.extend(off.to_le_bytes());
        central.extend(nb);
    }
    let cd_at = out.len() as u32;
    let n = files.len() as u16;
    out.extend(&central);
    out.extend(b"PK\x05\x06");
    out.extend([0u8; 4]);
    out.extend(n.to_le_bytes());
    out.extend(n.to_le_bytes());
    out.extend((central.len() as u32).to_le_bytes());
    out.extend(cd_at.to_le_bytes());
    out.extend(0u16.to_le_bytes());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip() {
        let z = write(&[
            ("가/나.md".into(), "# 제목\n본문".repeat(50).into_bytes()),
            ("b.md".into(), vec![]),
        ]);
        let es = entries(&z).unwrap();
        assert_eq!(es.len(), 2);
        assert_eq!(es[0].name, "가/나.md");
        assert_eq!(
            read(&z, &es[0]).unwrap(),
            "# 제목\n본문".repeat(50).into_bytes()
        );
        assert_eq!(read(&z, &es[1]).unwrap(), Vec::<u8>::new());
        assert!(entries(b"not a zip").is_err());
        let _ = std::fs::write(std::env::temp_dir().join("gnrs-zipcheck.zip"), &z); // 손으로 unzip -t 해 볼 수 있게
    }

    #[test]
    fn crc() {
        assert_eq!(crc32(b"123456789"), 0xcbf4_3926);
    }
}
