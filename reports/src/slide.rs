//! 산사태 — 산림청 산사태정보시스템 '강우반영 산사태위험도'(sansatai.forest.go.kr) 남부 지방 지도 · 경남 시군별 등급.
//!
//! 그림(상황판단회의 견본처럼, 2026-12-10): 가로로 남부 지방 전체(목포 ~ 대마도) · 범례는 그림 위(왼쪽 아래) ·
//! 그림 밑 표 = 경남 시군마다 평균 등급(산림 픽셀의 넓이 가중 평균)과 가장 높은 등급의 읍면동(`template/geo/경남읍면동.json`).
//!
//! - 지금 분석 판: `getRealTimeMapView.do` → `serviceUrl`(시간마다 `map-real_time_hazard_YYYYMMDDHH`) · `anlssDtm`.
//!   그림은 그 주소의 `/gis1/` 을 `/gis1/ictout/` 로 바꿔야 받힌다(사이트 JS 가 그렇게 부른다 — 그대로는 404).
//! - `…/rest/maps/HAZARD/image.png?viewBounds=…` — 경남 영역 한 장(배경 투명, EPSG:3857). 색 = 등급
//!   1 빨강(255,0,0) · 2 주황(255,201,0) · 3 연두(182,255,142) · 4 하늘(48,194,255) · 5 파랑(0,0,255).
//! - 바탕은 사이트와 같은 브이월드 위성 + 지명(Hybrid) 타일(키 `{VWORLD_KEY}` 는 앱이 채운다), 시군 선은
//!   `template/geo/경남시군.json`(tools/build_gn_geo.py). 시군별 등급은 그 선 안 픽셀을 센다.
//! - 지난 시각은 없다(사이트가 지금 판만 준다) — 과거 기준 보고서에도 '지금' 그림이 들어간다(제목에 분석 시각).
use crate::typhoon::{Canvas, PT};
use jaenan_core::Ctx;
use std::path::Path;

const SITE: &str = "https://sansatai.forest.go.kr";
const VWORLD: &str = "https://api.vworld.kr/req/wmts/1.0.0/{VWORLD_KEY}";
pub const GRADE_RGB: [[u8; 3]; 5] = [
    [255, 0, 0],
    [255, 201, 0],
    [182, 255, 142],
    [48, 194, 255],
    [0, 0, 255],
];
const Z: u32 = 10;
/// 그림 둘레(경도 · 위도) — 남부 지방 가로(목포 ~ 대마도). 경남(127.55~129.27, 34.47~35.95)이 다 들어간다
const BOX: (f64, f64, f64, f64) = (126.25, 34.35, 130.05, 35.95);
/// 다 그린 그림 가로(픽셀) — 보고서 본문 폭(165mm)에서 표 글씨가 읽히게
const OUT_W: u32 = 1800;
const R: f64 = 20037508.342789244;
/// 시군 이름 · 고리들(점 = (x, y))
pub type Rings = Vec<(String, Vec<Vec<(f64, f64)>>)>;

/// 시군 하나 — 픽셀 수(등급 1~5)
#[derive(Clone, Debug, Default)]
pub struct Sigun {
    pub name: String,
    pub n: [u64; 5],
}
impl Sigun {
    pub fn total(&self) -> u64 {
        self.n.iter().sum()
    }
    /// 가장 높은(숫자가 작은) 등급 1~5, 산림 픽셀이 없으면 None
    pub fn top(&self) -> Option<usize> {
        self.n.iter().position(|&v| v > 0).map(|i| i + 1)
    }
}

impl Sigun {
    /// 평균 등급 — 산림 픽셀 넓이 가중(1~5), 산림이 없으면 None
    pub fn avg(&self) -> Option<f64> {
        let t = self.total();
        (t > 0).then(|| {
            self.n
                .iter()
                .enumerate()
                .map(|(i, &v)| (i + 1) as f64 * v as f64)
                .sum::<f64>()
                / t as f64
        })
    }
}

/// 읍면동 하나 — 시군 · 이름 · 픽셀 수(등급 1~5)
#[derive(Clone, Debug, Default)]
pub struct Emd {
    pub sigun: String,
    pub name: String,
    pub n: [u64; 5],
}

pub struct Slide {
    pub png: Vec<u8>,
    /// 산림청 분석 시각 'YYYY-MM-DD HH:MM:SS'
    pub at: String,
    pub sigun: Vec<Sigun>,
    pub emd: Vec<Emd>,
}

impl Slide {
    /// 도 전체 픽셀 수(등급 1~5)
    /// 시군에서 가장 높은 등급의 읍면동 — (이름, 등급). 같은 등급이면 그 등급 넓이 비율이 큰 곳
    pub fn top_emd(&self, sigun: &str) -> Option<(String, usize)> {
        let s = Sigun {
            name: String::new(),
            n: self
                .emd
                .iter()
                .filter(|e| e.sigun == sigun)
                .fold([0; 5], |mut a, e| {
                    (0..5).for_each(|i| a[i] += e.n[i]);
                    a
                }),
        };
        let g = s.top()?;
        self.emd
            .iter()
            .filter(|e| e.sigun == sigun && e.n[g - 1] > 0)
            .max_by(|a, b| {
                let r = |e: &Emd| e.n[g - 1] as f64 / e.n.iter().sum::<u64>().max(1) as f64;
                r(a).total_cmp(&r(b))
            })
            .map(|e| (e.name.clone(), g))
    }
    pub fn all(&self) -> [u64; 5] {
        let mut a = [0u64; 5];
        for s in &self.sigun {
            for i in 0..5 {
                a[i] += s.n[i];
            }
        }
        a
    }
    /// '7.18. 20시'
    pub fn at_short(&self) -> String {
        let d: Vec<u32> = self
            .at
            .split(|c: char| !c.is_ascii_digit())
            .filter_map(|x| x.parse().ok())
            .collect();
        if d.len() >= 4 {
            format!("{}.{}. {}시", d[1], d[2], d[3])
        } else {
            self.at.clone()
        }
    }
    /// (현재위험도) 줄 — '- 도내 산사태 위험도 대부분 5등급(99.6%)으로 낮음 …'
    pub fn lines(&self) -> Vec<String> {
        let a = self.all();
        let tot: u64 = a.iter().sum();
        if tot == 0 {
            return vec!["- 산림청 위험도 그림에서 경남 산림을 찾지 못했습니다 — 산사태정보시스템에서 직접 확인".into()];
        }
        let pct = |v: u64| v as f64 * 100.0 / tot as f64;
        let main = (0..5).max_by_key(|&i| a[i]).unwrap();
        let word = |g: usize| ["매우 높음", "높음", "보통", "낮음", "매우 낮음"][g];
        let mut out = vec![];
        let hi: Vec<String> = (0..3)
            .filter(|&g| a[g] > 0)
            .map(|g| {
                let mut ss: Vec<&Sigun> = self.sigun.iter().filter(|s| s.n[g] > 0).collect();
                ss.sort_by(|x, y| y.n[g].cmp(&x.n[g]));
                let names: Vec<String> = ss.iter().take(6).map(|s| s.name.clone()).collect();
                let more = if ss.len() > 6 {
                    format!(" 등 {}개 시군", ss.len())
                } else {
                    String::new()
                };
                format!("{}등급 {:.1}%({}{more})", g + 1, pct(a[g]), names.join("·"))
            })
            .collect();
        if hi.is_empty() {
            out.push(format!(
                "- 도내 산사태 위험도 대부분 {}등급({:.1}%)으로 {}, 1~3등급 없음",
                main + 1,
                pct(a[main]),
                word(main)
            ));
        } else {
            out.push(format!(
                "- 도내 산사태 위험도 대부분 {}등급({:.1}%), 위험 지역 {}",
                main + 1,
                pct(a[main]),
                hi.join(", ")
            ));
        }
        out
    }
}

fn merc_px(lon: f64, lat: f64, w: f64) -> (f64, f64) {
    let x = (lon + 180.0) / 360.0 * w;
    let s = lat.to_radians();
    let y = (1.0 - (s.tan() + 1.0 / s.cos()).ln() / std::f64::consts::PI) / 2.0 * w;
    (x, y)
}

fn json(ctx: &mut Ctx, url: &str) -> Option<serde_json::Value> {
    serde_json::from_slice(&ctx.fetch.get(url).ok()?).ok()
}

/// 읍면동 선(위경도 고리) — template/geo/경남읍면동.json(지도 프로그램 emd.topo.json 을 위경도로). → (시군, 이름, 고리들)
/// 읍면동 — (시군, 이름, 고리들)
pub type EmdRings = Vec<(String, String, Vec<Vec<(f64, f64)>>)>;
pub fn emd_rings(root: &Path) -> EmdRings {
    let Some(j) = std::fs::read(root.join("template/geo/경남읍면동.json"))
        .ok()
        .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
    else {
        return vec![];
    };
    let pt = |p: &serde_json::Value| Some((p[0].as_f64()?, p[1].as_f64()?));
    j["emd"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|e| {
            let rings = e["rings"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|r| r.as_array().into_iter().flatten().filter_map(pt).collect())
                .collect();
            let t = |k: &str| e[k].as_str().unwrap_or("").to_string();
            (t("sigun"), t("name"), rings)
        })
        .collect()
}

/// 시군 선(위경도 고리) — template/geo/경남시군.json
pub fn sigun_rings(root: &Path) -> Rings {
    let Ok(b) = std::fs::read(root.join("template/geo/경남시군.json")) else {
        return vec![];
    };
    let Ok(j) = serde_json::from_slice::<serde_json::Value>(&b) else {
        return vec![];
    };
    j["sigun"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|s| {
                    let rings = s["rings"]
                        .as_array()
                        .map(|rs| {
                            rs.iter()
                                .map(|r| {
                                    r.as_array()
                                        .map(|ps| {
                                            ps.iter()
                                                .filter_map(|p| {
                                                    Some((p[0].as_f64()?, p[1].as_f64()?))
                                                })
                                                .collect()
                                        })
                                        .unwrap_or_default()
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                    (s["name"].as_str().unwrap_or("").to_string(), rings)
                })
                .collect()
        })
        .unwrap_or_default()
}

/// 고리들 안(짝홀) 픽셀 표시 — 줄마다 가로 구간
fn fill_mask(mask: &mut [u16], w: usize, h: usize, rings: &[Vec<(f64, f64)>], id: u16) {
    for y in 0..h {
        let yc = y as f64 + 0.5;
        let mut xs = vec![];
        for r in rings {
            for i in 0..r.len() {
                let (p, q) = (r[i], r[(i + 1) % r.len()]);
                if (p.1 <= yc && q.1 > yc) || (q.1 <= yc && p.1 > yc) {
                    xs.push(p.0 + (yc - p.1) / (q.1 - p.1) * (q.0 - p.0));
                }
            }
        }
        xs.sort_by(|a, b| a.partial_cmp(b).unwrap());
        for c in xs.chunks(2) {
            if let [a, b] = c {
                for x in (a.round().max(0.0) as usize)..(b.round().min(w as f64) as usize) {
                    mask[y * w + x] = id;
                }
            }
        }
    }
}

/// 지도 서버 x-anal 'YYYYMMDDHH' → 산림청 anlssDtm 꼴 'YYYY-MM-DD HH:00:00'(제목 · `at_short` 가 읽는다)
fn anal_text(a: &str) -> String {
    match (a.get(0..4), a.get(4..6), a.get(6..8), a.get(8..10)) {
        (Some(y), Some(m), Some(d), Some(h)) => format!("{y}-{m}-{d} {h}:00:00"),
        _ => a.to_string(),
    }
}

/// 산림청 지금 판 → 경남 지도 PNG + 시군별 등급. 못 받으면 Err(까닭)
pub fn slide_map(ctx: &mut Ctx, root: &Path) -> Result<Slide, String> {
    let wpx = 256.0 * (1u64 << Z) as f64;
    let (x0, y0) = merc_px(BOX.0, BOX.3, wpx);
    let (x1, y1) = merc_px(BOX.2, BOX.1, wpx);
    let (x0, y0, x1, y1) = (x0.floor(), y0.floor(), x1.ceil(), y1.ceil());
    let (mw, mh) = ((x1 - x0) as u32, (y1 - y0) as u32);
    let to_m = |px: f64, py: f64| (px / wpx * 2.0 * R - R, R - py / wpx * 2.0 * R);
    let (bl, bb) = to_m(x0, y1);
    let (br, bt) = to_m(x1, y0);

    // 위험도 — 자료 받는 곳이 서버 쪽이면 지도 서버(`/api/report-data/slide-img`, 같은 상자 · 크기, 분석 시각은 머리 x-anal).
    // 못 받으면(또는 기상청 직접만) 산림청 지금 판(getRealTimeMapView.do → serviceUrl · anlssDtm) → iServer HAZARD 그림
    let srv = format!(
        "{}?srs=3857&bbox={bl:.3},{bb:.3},{br:.3},{bt:.3}&w={mw}&h={mh}",
        jaenan_core::source::SLIDE_IMG
    );
    let mut hz = ctx
        .fetch
        .get(&srv)
        .ok()
        .and_then(|b| image::load_from_memory(&b).ok())
        .map(|i| i.to_rgba8())
        .filter(|i| i.dimensions() == (mw, mh));
    let mut at = hz
        .as_ref()
        .and_then(|_| ctx.fetch.last_anal())
        .map(|a| anal_text(&a))
        .unwrap_or_default();
    let mut hz_url = None;
    if hz.is_none() {
        let v = json(
            ctx,
            &format!("{SITE}/mhms_pub/mhms/lndsInfo/getRealTimeMapView.do"),
        )
        .ok_or("산림청 산사태정보시스템에 닿지 않음")?;
        let svc = v["serviceUrl"]
            .as_str()
            .filter(|s| !s.is_empty())
            .ok_or("산림청이 분석 판 주소를 주지 않음")?
            .replacen("/gis1/", "/gis1/ictout/", 1);
        at = v["anlssDtm"].as_str().unwrap_or("").to_string();
        let vb = format!(
            "{{\"leftBottom\":{{\"x\":{bl:.1},\"y\":{bb:.1}}},\"rightTop\":{{\"x\":{br:.1},\"y\":{bt:.1}}}}}"
        );
        hz_url = Some(format!(
            "{SITE}{svc}/maps/HAZARD/image.png?viewBounds={}&width={mw}&height={mh}&transparent=true&prjCoordSys=%7B%22epsgCode%22%3A3857%7D",
            vb.replace('{', "%7B")
                .replace('}', "%7D")
                .replace('"', "%22")
                .replace(':', "%3A")
                .replace(',', "%2C")
        ));
    }

    // 바탕 — 위성, 위험도, 지명
    let mut base = image::RgbaImage::from_pixel(mw, mh, image::Rgba([40, 52, 70, 255]));
    let tiles = |base: &mut image::RgbaImage, ctx: &mut Ctx, layer: &str, ext: &str| -> usize {
        let mut got = 0;
        for ty in (y0 / 256.0) as u32..=((y1 - 1.0) / 256.0) as u32 {
            for tx in (x0 / 256.0) as u32..=((x1 - 1.0) / 256.0) as u32 {
                let url = format!("{VWORLD}/{layer}/{Z}/{ty}/{tx}.{ext}");
                if let Some(im) = ctx
                    .fetch
                    .get(&url)
                    .ok()
                    .and_then(|b| image::load_from_memory(&b).ok())
                {
                    image::imageops::overlay(
                        base,
                        &im.to_rgba8(),
                        (tx as f64 * 256.0 - x0) as i64,
                        (ty as f64 * 256.0 - y0) as i64,
                    );
                    got += 1;
                }
            }
        }
        got
    };
    let sat = tiles(&mut base, ctx, "Satellite", "jpeg");
    if let Some(u) = &hz_url {
        hz = Some(
            ctx.fetch
                .get(u)
                .ok()
                .and_then(|b| image::load_from_memory(&b).ok())
                .ok_or("산림청 위험도 그림을 받지 못함")?
                .to_rgba8(),
        );
    }
    let hz = hz.ok_or("산림청 위험도 그림을 받지 못함")?;
    if hz.dimensions() != (mw, mh) {
        return Err(format!(
            "산림청 위험도 그림 크기가 다름({}x{})",
            hz.width(),
            hz.height()
        ));
    }

    // 시군 · 읍면동 칸(마스크) · 픽셀 세기
    let to_px = |rs: &Vec<Vec<(f64, f64)>>| -> Vec<Vec<(f64, f64)>> {
        rs.iter()
            .map(|r| {
                r.iter()
                    .map(|&(lo, la)| {
                        let (x, y) = merc_px(lo, la, wpx);
                        (x - x0, y - y0)
                    })
                    .collect()
            })
            .collect()
    };
    let px_rings: Rings = sigun_rings(root)
        .iter()
        .map(|(n, rs)| (n.clone(), to_px(rs)))
        .collect();
    let emd_px: EmdRings = emd_rings(root)
        .iter()
        .map(|(s, n, rs)| (s.clone(), n.clone(), to_px(rs)))
        .collect();
    let (w, h) = (mw as usize, mh as usize);
    let mut mask = vec![0u16; w * h];
    for (i, (_, rs)) in px_rings.iter().enumerate() {
        fill_mask(&mut mask, w, h, rs, i as u16 + 1);
    }
    let mut emask = vec![0u16; w * h];
    for (i, (_, _, rs)) in emd_px.iter().enumerate() {
        fill_mask(&mut emask, w, h, rs, i as u16 + 1);
    }
    let mut sg: Vec<Sigun> = px_rings
        .iter()
        .map(|(n, _)| Sigun {
            name: n.clone(),
            n: [0; 5],
        })
        .collect();
    let mut em: Vec<Emd> = emd_px
        .iter()
        .map(|(s, n, _)| Emd {
            sigun: s.clone(),
            name: n.clone(),
            n: [0; 5],
        })
        .collect();
    for (i, p) in hz.pixels().enumerate() {
        if p.0[3] < 128 || (mask[i] == 0 && emask[i] == 0) {
            continue;
        }
        if let Some(g) = GRADE_RGB
            .iter()
            .position(|c| (0..3).all(|k| (c[k] as i32 - p.0[k] as i32).abs() <= 24))
        {
            if mask[i] > 0 {
                sg[mask[i] as usize - 1].n[g] += 1;
            }
            if emask[i] > 0 {
                em[emask[i] as usize - 1].n[g] += 1;
            }
        }
    }

    // 겹치기 — 위험도(남부 지방 전체 · 견본처럼) · 지명
    for (b, p) in base.pixels_mut().zip(hz.pixels()) {
        let a = p.0[3] as f64 / 255.0 * 0.82;
        for k in 0..3 {
            b.0[k] = (b.0[k] as f64 * (1.0 - a) + p.0[k] as f64 * a).round() as u8;
        }
    }
    tiles(&mut base, ctx, "Hybrid", "png");
    if sat == 0 {
        // 바탕 지도를 못 받았으면(키 없음 · 막힘) 흰 바탕에 위험도만
        for b in base.pixels_mut() {
            if b.0[0..3] == [40, 52, 70] {
                b.0 = [250, 250, 250, 255];
            }
        }
    }
    let png = draw(&base, &px_rings, &at, &sg, &em)?;
    Ok(Slide {
        png,
        at,
        sigun: sg,
        emd: em,
    })
}

/// 등급 색을 흰색 쪽으로 — 표 칸 바탕
fn tint(c: [u8; 3], k: f64) -> [u8; 3] {
    c.map(|v| (v as f64 * k + 255.0 * (1.0 - k)).round() as u8)
}

/// 다 그리기 — 위: 지도(시군 선 · 왼쪽 아래 범례), 아래: 시군 표(평균 등급 · 가장 높은 읍면동)
fn draw(
    base: &image::RgbaImage,
    px_rings: &Rings,
    at: &str,
    sg: &[Sigun],
    em: &[Emd],
) -> Result<Vec<u8>, String> {
    let k = OUT_W as f64 / base.width() as f64;
    let mh = (base.height() as f64 * k).round() as u32;
    let map = image::imageops::resize(base, OUT_W, mh, image::imageops::FilterType::CatmullRom);
    let (row_h, max_h, pad) = (46.0, 70.0, 12.0);
    let table_h = row_h * 2.0 + max_h + pad * 2.0;
    let mut img =
        image::RgbImage::from_pixel(OUT_W, mh + table_h as u32, image::Rgb([255, 255, 255]));
    image::imageops::overlay(
        &mut img,
        &image::DynamicImage::ImageRgba8(map).to_rgb8(),
        0,
        0,
    );
    let mut cv = Canvas {
        img,
        font: crate::climate::hangul_font(),
    };
    for (_, rs) in px_rings {
        for r in rs {
            let mut pts: Vec<(f64, f64)> = r.iter().map(|&(x, y)| (x * k, y * k)).collect();
            if let Some(&f) = pts.first() {
                pts.push(f);
            }
            cv.line(&pts, 1.6, [255, 255, 255], None);
        }
    }
    let ink = [33, 37, 41];
    let gray = [90, 90, 90];

    // 범례 — 그림 위 왼쪽 아래(견본 자리)
    let at_s = Slide {
        png: vec![],
        at: at.to_string(),
        sigun: vec![],
        emd: vec![],
    }
    .at_short();
    let (lw, lh) = (560.0, 132.0);
    let (lx, ly) = (14.0, mh as f64 - lh - 14.0);
    cv.polygon(
        &[(lx, ly), (lx + lw, ly), (lx + lw, ly + lh), (lx, ly + lh)],
        [255, 255, 255],
        0.9,
    );
    cv.rect(lx, ly, lw, lh, None, Some([150, 150, 150]));
    cv.text(
        "강우반영 산사태위험도",
        lx + 16.0,
        ly + 12.0,
        12.0,
        ink,
        'l',
        't',
    );
    cv.text(
        &format!("산림청 · {at_s} 분석"),
        lx + lw - 16.0,
        ly + 16.0,
        9.5,
        gray,
        'r',
        't',
    );
    let sw = (lw - 32.0) / 5.0;
    for (g, c) in GRADE_RGB.iter().enumerate() {
        let x = lx + 16.0 + g as f64 * sw;
        cv.rect(
            x,
            ly + 54.0,
            sw - 10.0,
            24.0,
            Some(*c),
            Some([120, 120, 120]),
        );
        cv.text(
            &format!("{}등급", g + 1),
            x + (sw - 10.0) / 2.0,
            ly + 84.0,
            9.5,
            ink,
            'c',
            't',
        );
    }
    cv.text(
        "※ 5등급 → 1등급으로 갈수록 위험도 상승",
        lx + 16.0,
        ly + lh - 8.0,
        8.5,
        gray,
        'l',
        'b',
    );

    // 시군 표 — 구분 | 시군 열여덟
    let order: Vec<&Sigun> = {
        let mut v: Vec<&Sigun> = sg.iter().collect();
        v.sort_by_key(|s| {
            jaenan_core::SIGUN
                .iter()
                .position(|x| *x == s.name)
                .unwrap_or(99)
        });
        v
    };
    let slide = Slide {
        png: vec![],
        at: String::new(),
        sigun: vec![],
        emd: em.to_vec(),
    };
    let x0 = pad;
    let head_w = 96.0;
    let n = order.len().max(1) as f64;
    let cw = (OUT_W as f64 - pad * 2.0 - head_w) / n;
    let y0 = mh as f64 + pad;
    let rows = [(y0, row_h), (y0 + row_h, row_h), (y0 + row_h * 2.0, max_h)];
    let line = [170, 170, 170];
    cv.rect(x0, y0, head_w, row_h, Some([236, 239, 243]), Some(line));
    cv.text(
        "구분",
        x0 + head_w / 2.0,
        y0 + row_h / 2.0,
        10.5,
        ink,
        'c',
        'c',
    );
    cv.rect(
        x0,
        rows[1].0,
        head_w,
        row_h,
        Some([236, 239, 243]),
        Some(line),
    );
    cv.text(
        "평균",
        x0 + head_w / 2.0,
        rows[1].0 + row_h / 2.0,
        10.5,
        ink,
        'c',
        'c',
    );
    cv.rect(
        x0,
        rows[2].0,
        head_w,
        max_h,
        Some([236, 239, 243]),
        Some(line),
    );
    cv.text(
        "최대",
        x0 + head_w / 2.0,
        rows[2].0 + max_h / 2.0,
        10.5,
        ink,
        'c',
        'c',
    );
    for (i, s) in order.iter().enumerate() {
        let x = x0 + head_w + i as f64 * cw;
        let cx = x + cw / 2.0;
        cv.rect(x, rows[0].0, cw, row_h, Some([236, 239, 243]), Some(line));
        cv.text(&s.name, cx, rows[0].0 + row_h / 2.0, 10.5, ink, 'c', 'c');
        match s.avg() {
            Some(a) => {
                let g = (a.round() as usize).clamp(1, 5);
                cv.rect(
                    x,
                    rows[1].0,
                    cw,
                    row_h,
                    Some(tint(GRADE_RGB[g - 1], 0.28)),
                    Some(line),
                );
                cv.text(
                    &format!("{a:.1}"),
                    cx,
                    rows[1].0 + row_h / 2.0,
                    10.5,
                    ink,
                    'c',
                    'c',
                );
            }
            None => {
                cv.rect(x, rows[1].0, cw, row_h, None, Some(line));
                cv.text("-", cx, rows[1].0 + row_h / 2.0, 10.5, gray, 'c', 'c');
            }
        }
        match slide.top_emd(&s.name) {
            Some((name, g)) => {
                let name = if g == 5 {
                    "전 지역".to_string()
                } else {
                    name
                }; // 모두 5등급이면 고를 곳이 없다
                cv.rect(
                    x,
                    rows[2].0,
                    cw,
                    max_h,
                    Some(tint(GRADE_RGB[g - 1], 0.28)),
                    Some(line),
                );
                // 긴 이름은 칸에 맞게 줄인다
                let mut pt = 9.5;
                while pt > 6.5 && cv.text_w(&name, pt * PT) > cw - 8.0 {
                    pt -= 0.5;
                }
                cv.text(&name, cx, rows[2].0 + max_h * 0.34, pt, ink, 'c', 'c');
                cv.text(
                    &format!("({g})"),
                    cx,
                    rows[2].0 + max_h * 0.72,
                    9.5,
                    ink,
                    'c',
                    'c',
                );
            }
            None => {
                cv.rect(x, rows[2].0, cw, max_h, None, Some(line));
                cv.text("-", cx, rows[2].0 + max_h / 2.0, 10.5, gray, 'c', 'c');
            }
        }
    }
    let mut png = vec![];
    cv.img
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    Ok(png)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .to_path_buf()
    }

    #[test]
    fn 읍면동_선을_읽고_가장_높은_곳을_고른다() {
        let e = emd_rings(&root());
        assert!(
            e.len() > 300
                && e.iter()
                    .all(|(s, n, r)| !s.is_empty() && !n.is_empty() && !r.is_empty())
        );
        let sl = Slide {
            png: vec![],
            at: String::new(),
            sigun: vec![],
            emd: vec![
                Emd {
                    sigun: "창원".into(),
                    name: "가동".into(),
                    n: [0, 0, 0, 10, 90],
                },
                Emd {
                    sigun: "창원".into(),
                    name: "나동".into(),
                    n: [0, 0, 0, 50, 50],
                },
                Emd {
                    sigun: "진주".into(),
                    name: "다동".into(),
                    n: [0, 0, 0, 0, 100],
                },
            ],
        };
        assert_eq!(sl.top_emd("창원"), Some(("나동".into(), 4)));
        assert_eq!(sl.top_emd("진주"), Some(("다동".into(), 5)));
        assert_eq!(sl.top_emd("합천"), None);
        let s = Sigun {
            name: "x".into(),
            n: [0, 0, 0, 1, 1],
        };
        assert_eq!(s.avg(), Some(4.5));
    }

    /// 그림 꼴 — 지도 아래 표가 붙는다(받기 없이 빈 바탕으로)
    #[test]
    fn 그림_밑에_시군_표() {
        let base = image::RgbaImage::from_pixel(900, 460, image::Rgba([30, 40, 60, 255]));
        let sg: Vec<Sigun> = jaenan_core::SIGUN
            .iter()
            .map(|n| Sigun {
                name: n.to_string(),
                n: [0, 0, 1, 2, 7],
            })
            .collect();
        let png = draw(&base, &vec![], "2026-12-10 22:00:00", &sg, &[]).unwrap();
        let (w, h) = jaenan_hwp::png_size(&png).unwrap();
        assert_eq!(w, OUT_W);
        assert!(h > 920 + 150, "{h}");
    }
}
