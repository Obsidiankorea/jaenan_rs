//! 서식을 HWPX 로 — `cargo run -p jaenan-hwp --example to_hwpx -- <서식>...` (그 자리에 덮어쓴다)
//! 바꾼 뒤 칸(이름 · 값 · 자리) · 표 · 그림이 원본과 같은지 견주고, 다르면 쓰지 않는다.
//! 원본에 끝 표시 없이 남은 반쪽 누름틀은(원본에서 칸으로 안 보임) HWPX 가 온전한 빈 칸으로 되살리므로 지운다.
use jaenan_hwp::{Doc, field_key as key};

fn main() {
    let mut bad = 0;
    for p in std::env::args().skip(1) {
        let bytes = std::fs::read(&p).unwrap();
        let mut d = Doc::open(&bytes).unwrap();
        let before = d.snapshot();
        let keys: Vec<String> = d
            .fields()
            .iter()
            .filter(|f| !f.name.is_empty())
            .map(key)
            .collect();
        let x = d.export_hwpx().unwrap();
        let mut d2 = Doc::open(&x).unwrap();
        // 원본에 없던 칸(반쪽 누름틀이 되살아난 것) — 본문 문단에 있는 것만 지운다
        let mut removed = vec![];
        let extra: Vec<_> = d2
            .fields()
            .into_iter()
            .filter(|f| !f.name.is_empty() && !keys.contains(&key(f)))
            .collect();
        for f in extra.iter().rev() {
            if f.location.path.is_empty() {
                d2.core
                    .remove_field_at(
                        f.location.section_index,
                        f.location.para_index,
                        f.start_char_idx,
                    )
                    .unwrap();
                removed.push(key(f));
            }
        }
        let x = if removed.is_empty() {
            x
        } else {
            d2.export_hwpx().unwrap()
        };
        let after = Doc::open(&x).unwrap().snapshot();
        let same = ["fields", "tables", "pictures"].map(|k| before[k] == after[k]);
        let ok = same.iter().all(|s| *s);
        println!(
            "{} {p}  {}→{} KB  칸·표·그림 같음 {:?}  지운 반쪽 칸 {:?}",
            if ok { "✓" } else { "✗" },
            bytes.len() / 1024,
            x.len() / 1024,
            same,
            removed
        );
        if ok {
            if !bytes.starts_with(b"PK") || bytes != x {
                std::fs::write(&p, &x).unwrap();
            }
        } else {
            bad += 1;
            let (fa, fb) = (
                before["fields"].as_array().unwrap(),
                after["fields"].as_array().unwrap(),
            );
            println!("    칸 {} → {}", fa.len(), fb.len());
            if let Some(i) = (0..fa.len()).find(|&i| fb.get(i) != Some(&fa[i])) {
                println!(
                    "    {i}번째부터 다름: {:?} → {:?}",
                    &fa[i..(i + 3).min(fa.len())],
                    fb.get(i..(i + 3).min(fb.len()))
                );
            }
        }
    }
    std::process::exit(bad);
}
