//! 칸에 그림 넣기 — 서버판 rhwp_report.그림넣기 + rhwp_pictures.mjs 의 맞추는 법 그대로.
//!
//! - `Height(h)`: 높이 h mm, 가로는 비율대로(정수 mm) · `Width(h)`: 칸 폭 안 · 높이 h 까지(칸이 자라는 칸 — 로고)
//! - `Cover(h)`: 칸 폭 꽉 · 높이 h(없으면 칸 높이). **넣기 전에 칸들을 먼저 다 재고**(한 줄에 그림이 여럿이면 앞 그림이 줄을 키운다)
//!   그림을 칸 비율로 가운데에서 잘라 둔다(rhwp_report.가운데자르기)
//! - `Fill` · `Fit`: 칸 안쪽에 꽉 / 비율대로

use jaenan_hwp::{Doc, Fit};
use std::io::Cursor;

#[derive(Clone, Debug)]
pub enum PicFit {
    Height(f64),
    Width(Option<f64>),
    Cover(Option<f64>),
    Fill,
    Fit,
}

#[derive(Clone)]
pub struct Pic {
    pub field: String,
    pub png: Vec<u8>,
    pub fit: PicFit,
}

/// 그림을 가로 : 세로 = ratio 로 가운데에서 자른다(PNG 로 다시 쓴다)
pub fn center_crop(png: &[u8], ratio: f64) -> Result<Vec<u8>, String> {
    let im = image::load_from_memory(png).map_err(|e| e.to_string())?;
    let (w, h) = (im.width() as f64, im.height() as f64);
    let (x, y, cw, ch) = if w / h > ratio {
        let nw = (h * ratio).round();
        (((w - nw) / 2.0).floor(), 0.0, nw, h)
    } else {
        let nh = (w / ratio).round();
        (0.0, ((h - nh) / 2.0).floor(), w, nh)
    };
    let c = im.crop_imm(x as u32, y as u32, cw as u32, ch as u32);
    let mut out = vec![];
    c.write_to(&mut Cursor::new(&mut out), image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    Ok(out)
}

/// 남색 머리띠로 나뉜 묶음 그림의 마디들 — [(위 y, 아래 y)…], 위에서부터.
/// 머리띠 = 가로 절반 넘게 남색인 줄이 4줄 넘게 이어진 곳. 마디는 머리띠에서 다음 머리띠 앞까지(끝의 흰 줄은 뺀다).
/// 날씨해설 그림(`fax_wcmt_…_1.png`)이 '강수지역 분포도' 와 '기온 분포도' 를 한 장에 위아래로 붙여 낸다
pub fn header_sections(png: &[u8]) -> Result<Vec<(u32, u32)>, String> {
    let im = image::load_from_memory(png)
        .map_err(|e| e.to_string())?
        .to_rgb8();
    let (w, h) = im.dimensions();
    let row =
        |y: u32, f: &dyn Fn([u8; 3]) -> bool| (0..w).filter(|&x| f(im.get_pixel(x, y).0)).count();
    let navy = |p: [u8; 3]| {
        let [r, g, b] = p.map(i32::from);
        b > 60 && b - r > 25 && r < 80 && g < 100
    };
    let white = |p: [u8; 3]| p.iter().all(|&c| c > 235);
    let mut starts = vec![];
    let mut run = 0u32;
    for y in 0..h {
        if row(y, &navy) * 2 > w as usize {
            run += 1;
            if run == 5 {
                starts.push(y - 4);
            }
        } else {
            run = 0;
        }
    }
    let ends = starts.iter().skip(1).copied().chain([h]);
    Ok(starts
        .iter()
        .zip(ends)
        .map(|(&s, e)| {
            let mut e = e;
            while e > s + 1 && row(e - 1, &white) == w as usize {
                e -= 1;
            }
            (s, e)
        })
        .collect())
}

/// 그림의 y0..y1 줄만 남긴다(가로는 그대로, 위아래 2픽셀 여백)
pub fn crop_rows(png: &[u8], y0: u32, y1: u32) -> Result<Vec<u8>, String> {
    let im = image::load_from_memory(png).map_err(|e| e.to_string())?;
    let (a, b) = (y0.saturating_sub(2), (y1 + 2).min(im.height()));
    let c = im.crop_imm(0, a, im.width(), b.saturating_sub(a).max(1));
    let mut out = vec![];
    c.write_to(&mut Cursor::new(&mut out), image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    Ok(out)
}

/// 긴 쪽을 max 픽셀 안으로 줄인다(PIL thumbnail — 비율 유지, 키우지 않는다)
pub fn thumbnail(png: &[u8], max: u32) -> Result<Vec<u8>, String> {
    let im = image::load_from_memory(png).map_err(|e| e.to_string())?;
    let im = if im.width() > max || im.height() > max {
        im.thumbnail(max, max)
    } else {
        im
    };
    let mut out = vec![];
    im.to_rgb8()
        .write_to(&mut Cursor::new(&mut out), image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    Ok(out)
}

/// 그림들을 넣는다 → (넣은 칸, 못 넣은 것)
pub fn place(doc: &mut Doc, pics: &[Pic]) -> (Vec<String>, Vec<String>) {
    // cover 칸은 먼저 다 잰다
    let mut sizes = std::collections::HashMap::new();
    for p in pics {
        if let PicFit::Cover(h) = p.fit
            && let Some(f) = doc
                .fields()
                .into_iter()
                .find(|f| f.name == p.field && !f.location.path.is_empty())
            && let Ok((cw, ch)) = doc.cell_inner_mm(&f)
        {
            sizes.insert(p.field.clone(), (cw, h.unwrap_or(ch)));
        }
    }
    let (mut placed, mut skipped) = (vec![], vec![]);
    for p in pics {
        let r = match p.fit {
            PicFit::Height(h) => doc.picture_in_field(&p.field, &p.png, Fit::Height(h)),
            PicFit::Width(h) => doc.picture_in_field(&p.field, &p.png, Fit::Width(h)),
            PicFit::Fill => doc.picture_in_field(&p.field, &p.png, Fit::Fill),
            PicFit::Fit => doc.picture_in_field(&p.field, &p.png, Fit::Fit),
            PicFit::Cover(h) => match sizes.get(&p.field) {
                Some(&(cw, hh)) if cw > 1.0 && hh > 1.0 => center_crop(&p.png, cw / hh)
                    .and_then(|png| doc.picture_in_field(&p.field, &png, Fit::Size(cw, hh))),
                _ => doc.picture_in_field(&p.field, &p.png, Fit::Width(h)), // 못 재면 칸 폭 안 · 높이 h 까지
            },
        };
        match r {
            Ok(()) => placed.push(p.field.clone()),
            Err(e) => skipped.push(format!("{}: {e}", p.field)),
        }
    }
    (placed, skipped)
}
