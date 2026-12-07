//! 산사태 — 산림청 산사태정보시스템 '강우반영 산사태위험도'(sansatai.forest.go.kr) 경남 지도 · 시군별 등급.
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
/// 경남 둘레(경도 · 위도)
const BOX: (f64, f64, f64, f64) = (127.55, 34.47, 129.27, 35.95);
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

pub struct Slide {
    pub png: Vec<u8>,
    /// 산림청 분석 시각 'YYYY-MM-DD HH:MM:SS'
    pub at: String,
    pub sigun: Vec<Sigun>,
}

impl Slide {
    /// 도 전체 픽셀 수(등급 1~5)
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
fn fill_mask(mask: &mut [u8], w: usize, h: usize, rings: &[Vec<(f64, f64)>], id: u8) {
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

    // 시군 칸(마스크) · 픽셀 세기
    let rings = sigun_rings(root);
    let px_rings: Rings = rings
        .iter()
        .map(|(n, rs)| {
            (
                n.clone(),
                rs.iter()
                    .map(|r| {
                        r.iter()
                            .map(|&(lo, la)| {
                                let (x, y) = merc_px(lo, la, wpx);
                                (x - x0, y - y0)
                            })
                            .collect()
                    })
                    .collect(),
            )
        })
        .collect();
    let (w, h) = (mw as usize, mh as usize);
    let mut mask = vec![0u8; w * h];
    for (i, (_, rs)) in px_rings.iter().enumerate() {
        fill_mask(&mut mask, w, h, rs, i as u8 + 1);
    }
    let mut sg: Vec<Sigun> = px_rings
        .iter()
        .map(|(n, _)| Sigun {
            name: n.clone(),
            n: [0; 5],
        })
        .collect();
    for (i, p) in hz.pixels().enumerate() {
        if p.0[3] < 128 {
            continue;
        }
        let id = mask[i];
        if id == 0 {
            continue;
        }
        if let Some(g) = GRADE_RGB
            .iter()
            .position(|c| (0..3).all(|k| (c[k] as i32 - p.0[k] as i32).abs() <= 24))
        {
            sg[id as usize - 1].n[g] += 1;
        }
    }

    // 겹치기 — 위험도(경남 밖은 흐리게) · 지명
    for (i, (b, p)) in base.pixels_mut().zip(hz.pixels()).enumerate() {
        let a = p.0[3] as f64 / 255.0 * if mask[i] > 0 { 0.85 } else { 0.35 };
        for k in 0..3 {
            b.0[k] = (b.0[k] as f64 * (1.0 - a) + p.0[k] as f64 * a).round() as u8;
        }
        if mask[i] == 0 {
            for c in &mut b.0[..3] {
                *c = (*c as f64 * 0.72).round() as u8; // 경남 밖은 어둡게
            }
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

    // 지도는 가로 MAP_W 로 줄여(보고서 본문 폭에서 범례 글씨가 읽히게) 오른쪽에 판 — 제목 · 범례 · 시군별 가장 높은 등급
    const MAP_W: u32 = 900;
    let k = MAP_W as f64 / mw as f64;
    let (mw, mh) = (MAP_W, (mh as f64 * k).round() as u32);
    let base = image::imageops::resize(&base, mw, mh, image::imageops::FilterType::CatmullRom);
    let pw = 440u32;
    let mut img = image::RgbImage::from_pixel(mw + pw, mh, image::Rgb([255, 255, 255]));
    image::imageops::overlay(
        &mut img,
        &image::DynamicImage::ImageRgba8(base).to_rgb8(),
        0,
        0,
    );
    let mut cv = Canvas {
        img,
        font: crate::climate::hangul_font(),
    };
    for (_, rs) in &px_rings {
        for r in rs {
            let mut pts: Vec<(f64, f64)> = r.iter().map(|&(x, y)| (x * k, y * k)).collect();
            pts.push(pts[0]);
            cv.line(&pts, 1.8, [255, 255, 255], None);
        }
    }
    let px = mw as f64 + 26.0;
    let ink = [33, 37, 41];
    let mut y = 24.0;
    cv.text("강우반영 산사태위험도", px, y, 20.0, ink, 'l', 't');
    y += 20.0 * PT + 12.0;
    cv.text(
        &format!(
            "산림청 · {} 분석",
            Slide {
                png: vec![],
                at: at.clone(),
                sigun: vec![]
            }
            .at_short()
        ),
        px,
        y,
        13.0,
        [90, 90, 90],
        'l',
        't',
    );
    y += 13.0 * PT + 26.0;
    for g in 0..5 {
        cv.rect(px, y, 40.0, 26.0, Some(GRADE_RGB[g]), Some([120, 120, 120]));
        cv.text(
            &format!(
                "{}등급  {}",
                g + 1,
                ["매우 높음", "높음", "보통", "낮음", "매우 낮음"][g]
            ),
            px + 54.0,
            y + 13.0,
            14.0,
            ink,
            'l',
            'c',
        );
        y += 38.0;
    }
    y += 18.0;
    cv.text("시군별 가장 높은 등급", px, y, 14.0, ink, 'l', 't');
    y += 14.0 * PT + 14.0;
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
    let colw = (pw as f64 - 40.0) / 2.0;
    for (i, s) in order.iter().enumerate() {
        let (cx, cy) = (px + (i % 2) as f64 * colw, y + (i / 2) as f64 * 34.0);
        let (fill, label) = match s.top() {
            Some(g) => (GRADE_RGB[g - 1], format!("{} {}등급", s.name, g)),
            None => ([230, 230, 230], format!("{} -", s.name)),
        };
        cv.rect(cx, cy, 22.0, 22.0, Some(fill), Some([120, 120, 120]));
        cv.text(&label, cx + 32.0, cy + 11.0, 13.0, ink, 'l', 'c');
    }
    cv.text(
        "※ 5등급 → 1등급으로 갈수록 위험도 상승",
        px,
        mh as f64 - 20.0,
        11.0,
        [90, 90, 90],
        'l',
        'b',
    );
    let mut png = vec![];
    cv.img
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    Ok(Slide { png, at, sigun: sg })
}
