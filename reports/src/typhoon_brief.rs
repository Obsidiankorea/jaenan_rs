//! 태풍 4기관 브리핑 — 휴대폰으로 보는 예상진로 · 반경 · 경남 강풍권 시간, HTML 한 파일(자료를 파일 안에).
//! 서버판 `server/typhoon_brief.py` 만들기 + `server/typhoon.py` 브리핑 · _브리핑쪽 · 샘플브리핑.
//!
//! - 바탕도: 기상청 태풍 지도 서버(typgis WMS, 람베르트) → JPEG(품질 80) data URL
//! - 진로(지난 분석 · 예측) · 3시간마다 강풍(15m/s) · 폭풍(25m/s) 반경 영역 · 70% 확률 띠 · 창원 강풍권/폭풍권 · 거리 — 바탕도 픽셀 좌표
//! - 기관은 지금 기상청 하나(agencies). 페이지는 template/typhoon_brief/page.html 그대로, 자료를 `<script id="brief-data">` 로 넣는다
//! - 파이썬과 다른 점: 바탕도를 못 받으면 파이썬은 실패하지만 여기서는 빈 바탕(연한 하늘색)으로 낸다

use crate::climate;
use crate::typhoon::{self, Lcc, Row, TyphoonArgs};
use chrono::{Duration, NaiveDateTime};
use jaenan_core::Ctx;
use serde_json::{Value, json};
use std::path::Path;

const CHANGWON: (f64, f64) = (35.23, 128.68);
const DIRS: [&str; 16] = [
    "N", "NNE", "NE", "ENE", "E", "ESE", "SE", "SSE", "S", "SSW", "SW", "WSW", "W", "WNW", "NW",
    "NNW",
];

fn bearing(d: &str) -> Option<f64> {
    DIRS.iter().position(|x| *x == d).map(|i| i as f64 * 22.5)
}

/// 두 점 사이 거리(km, 구면)
pub fn km(a: (f64, f64), b: (f64, f64)) -> f64 {
    let (la1, lo1, la2, lo2) = (
        a.0.to_radians(),
        a.1.to_radians(),
        b.0.to_radians(),
        b.1.to_radians(),
    );
    let h = ((la2 - la1) / 2.0).sin().powi(2)
        + la1.cos() * la2.cos() * ((lo2 - lo1) / 2.0).sin().powi(2);
    2.0 * 6371.0 * h.sqrt().asin()
}

/// 중심에서 방위마다 반경 → [(경도, 위도)] 36점. 예외방향(ed) 쪽은 예외반경(er)으로 부드럽게
pub fn area(lat: f64, lon: f64, r: f64, ed: Option<&str>, er: Option<f64>) -> Vec<(f64, f64)> {
    let n = 36;
    (0..n)
        .map(|i| {
            let b = 360.0 * i as f64 / n as f64;
            let mut d = r;
            if let (Some(bd), Some(er)) = (ed.and_then(bearing), er.filter(|x| *x != 0.0)) {
                let diff = ((b - bd + 180.0).rem_euclid(360.0) - 180.0).abs();
                d = r
                    + (er - r)
                        * if diff < 90.0 {
                            diff.to_radians().cos().max(0.0).powi(2)
                        } else {
                            0.0
                        };
            }
            (
                lon + d / (111.0 * lat.to_radians().cos()) * b.to_radians().sin(),
                lat + d / 111.0 * b.to_radians().cos(),
            )
        })
        .collect()
}

/// 볼록 껍질(파이썬 껍질 — 단조 사슬)
#[allow(clippy::type_complexity)]
pub fn hull(pts: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let mut p: Vec<(f64, f64)> = pts.to_vec();
    p.sort_by(|a, b| a.partial_cmp(b).unwrap());
    p.dedup();
    if p.len() < 3 {
        return p;
    }
    let cr = |o: (f64, f64), a: (f64, f64), b: (f64, f64)| {
        (a.0 - o.0) * (b.1 - o.1) - (a.1 - o.1) * (b.0 - o.0)
    };
    let (mut lo, mut up): (Vec<(f64, f64)>, Vec<(f64, f64)>) = (vec![], vec![]);
    for &x in &p {
        while lo.len() >= 2 && cr(lo[lo.len() - 2], lo[lo.len() - 1], x) <= 0.0 {
            lo.pop();
        }
        lo.push(x);
    }
    for &x in p.iter().rev() {
        while up.len() >= 2 && cr(up[up.len() - 2], up[up.len() - 1], x) <= 0.0 {
            up.pop();
        }
        up.push(x);
    }
    lo.pop();
    up.pop();
    lo.extend(up);
    lo
}

/// 예측 행들 사이 t 시각 값(직선) — (위도, 경도, 풍속, 강풍, 폭풍, 강풍 예외방향, 강풍 예외반경)
fn between(rows: &[Row], t: NaiveDateTime) -> (f64, f64, f64, f64, f64, String, f64) {
    let z = |v: Option<f64>| v.unwrap_or(0.0);
    for w in rows.windows(2) {
        let (a, b) = (&w[0], &w[1]);
        if a.tm <= t && t <= b.tm {
            let f = (t - a.tm).num_seconds() as f64 / 1f64.max((b.tm - a.tm).num_seconds() as f64);
            let v = |x: Option<f64>, y: Option<f64>| z(x) + (z(y) - z(x)) * f;
            let near = if f < 0.5 { a } else { b };
            return (
                v(Some(a.lat), Some(b.lat)),
                v(Some(a.lon), Some(b.lon)),
                v(a.ws, b.ws),
                v(a.r15, b.r15),
                v(a.r25, b.r25),
                near.ed15.clone(),
                v(a.er15, b.er15),
            );
        }
    }
    let r = rows.last().unwrap();
    (
        r.lat,
        r.lon,
        z(r.ws),
        z(r.r15),
        z(r.r25),
        r.ed15.clone(),
        z(r.er15),
    )
}

fn r1(x: f64) -> f64 {
    format!("{x:.1}").parse().unwrap_or(x)
}
fn pr(x: f64) -> i64 {
    jaenan_core::short::py_round(x)
}
fn hours(t: NaiveDateTime, t0: NaiveDateTime) -> i64 {
    pr((t - t0).num_seconds() as f64 / 3600.0)
}

/// 브리핑 자료(JSON) — 파이썬 typhoon_brief.만들기
pub fn data(ctx: &mut Ctx, ty: &typhoon::Typhoon, an: &[Row], fc: &[Row]) -> Value {
    let lcc = Lcc::new();
    let t0 = fc[0].tm;
    let mut pts: Vec<(f64, f64)> = an[an.len().saturating_sub(24)..]
        .iter()
        .chain(fc)
        .map(|r| (r.lon, r.lat))
        .collect();
    pts.extend([(126.0, 38.5), (131.0, 34.0)]);
    let lo0 = pts.iter().map(|x| x.0).fold(f64::MAX, f64::min) - 3.0;
    let lo1 = pts.iter().map(|x| x.0).fold(f64::MIN, f64::max) + 3.0;
    let la0 = pts.iter().map(|x| x.1).fold(f64::MAX, f64::min) - 3.0;
    let la1 = pts.iter().map(|x| x.1).fold(f64::MIN, f64::max) + 3.0;
    let corners: Vec<(f64, f64)> = [lo0, (lo0 + lo1) / 2.0, lo1]
        .iter()
        .flat_map(|lo| [la0, la1].map(|la| lcc.xy(*lo, la)))
        .collect();
    let x0 = corners.iter().map(|c| c.0).fold(f64::MAX, f64::min);
    let x1 = corners.iter().map(|c| c.0).fold(f64::MIN, f64::max);
    let (mut y0, mut y1) = (
        corners.iter().map(|c| c.1).fold(f64::MAX, f64::min),
        corners.iter().map(|c| c.1).fold(f64::MIN, f64::max),
    );
    if (x1 - x0) / (y1 - y0) > 1.2 {
        let d = ((x1 - x0) / 1.2 - (y1 - y0)) / 2.0;
        (y0, y1) = (y0 - d, y1 + d);
    }
    let w = 1100u32;
    let h = pr(w as f64 * (y1 - y0) / (x1 - x0)) as u32;
    let url = format!(
        "{}&WIDTH={w}&HEIGHT={h}&BBOX={},{},{},{}",
        typhoon::WMS,
        typhoon::pyf(x0),
        typhoon::pyf(y0),
        typhoon::pyf(x1),
        typhoon::pyf(y1)
    );
    let img = ctx
        .fetch
        .get(&url)
        .ok()
        .and_then(|b| image::load_from_memory(&b).ok())
        .map(|im| im.to_rgb8())
        .unwrap_or_else(|| image::RgbImage::from_pixel(w, h, image::Rgb([0xEA, 0xF4, 0xFB])));
    let mut jpg = vec![];
    let _ = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpg, 80).encode_image(&img);
    let base = {
        use base64::Engine;
        format!(
            "data:image/jpeg;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(&jpg)
        )
    };
    let (wf, hf) = (w as f64, h as f64);
    let pm = |x: f64, y: f64| json!([r1((x - x0) / (x1 - x0) * wf), r1((y1 - y) / (y1 - y0) * hf)]);
    let p = |lon: f64, lat: f64| {
        let (x, y) = lcc.xy(lon, lat);
        pm(x, y)
    };

    let end = fc.last().unwrap().tm;
    let (mut hs, mut frames, mut gale, mut storm, mut dist) =
        (vec![], vec![], vec![], vec![], vec![]);
    let mut t = t0;
    while t <= end {
        let (la, lo, _ws, r15, r25, ed, er) = between(fc, t);
        let d = km((la, lo), CHANGWON);
        let hh = hours(t, t0);
        hs.push(json!(hh));
        dist.push(json!(pr(d)));
        gale.push(json!(r15 != 0.0 && d <= r15));
        storm.push(json!(r25 != 0.0 && d <= r25));
        let p15: Vec<Value> = if r15 != 0.0 {
            area(la, lo, r15, Some(&ed), Some(er))
                .iter()
                .map(|(x, y)| p(*x, *y))
                .collect()
        } else {
            vec![]
        };
        let p25: Vec<Value> = if r25 != 0.0 {
            area(la, lo, r25, None, None)
                .iter()
                .map(|(x, y)| p(*x, *y))
                .collect()
        } else {
            vec![]
        };
        frames.push(json!({"h": hh, "label": typhoon::time_text(t), "r15": pr(r15), "r25": pr(r25), "pos": p(lo, la), "p15": p15, "p25": p25}));
        t += Duration::hours(3);
    }
    let mut cone = vec![];
    for w2 in fc.windows(2) {
        let c = |r: &Row| match r.rad.filter(|x| *x != 0.0) {
            Some(rad) => area(r.lat, r.lon, rad, None, None),
            None => vec![(r.lon, r.lat)],
        };
        let ms: Vec<(f64, f64)> = c(&w2[0])
            .into_iter()
            .chain(c(&w2[1]))
            .map(|(lo, la)| lcc.xy(lo, la))
            .collect();
        cone.push(Value::Array(
            hull(&ms).iter().map(|(x, y)| pm(*x, *y)).collect(),
        ));
    }
    let mut grid = vec![];
    let mut la = ((la0 / 5.0).floor() * 5.0) as i64;
    while la < la1 as i64 + 6 {
        let pts: Vec<Value> = (lo0 as i64 - 10..lo1 as i64 + 11)
            .step_by(2)
            .map(|lo| p(lo as f64, la as f64))
            .collect();
        grid.push(json!({"label": format!("{la}°N"), "pts": pts}));
        la += 5;
    }
    let mut lo = ((lo0 / 5.0).floor() * 5.0) as i64;
    while lo < lo1 as i64 + 6 {
        let pts: Vec<Value> = (la0 as i64 - 8..la1 as i64 + 9)
            .step_by(2)
            .map(|la| p(lo as f64, la as f64))
            .collect();
        grid.push(json!({"label": format!("{lo}°E"), "pts": pts}));
        lo += 5;
    }
    let zones: Vec<Value> = typhoon::ZONES
        .iter()
        .zip(["#1F4FD8", "#F07F17", "#D8261F"])
        .map(|((n, la, lo), c)| {
            let mut pts: Vec<Value> = (0..=(60.0 - la) as i64)
                .rev()
                .map(|i| p(*lo, la + i as f64))
                .collect();
            pts.extend((1..(lo - 95.0) as i64).map(|i| p(lo - i as f64, *la)));
            json!({"name": format!("{n}구역"), "color": c, "pts": pts})
        })
        .collect();
    let ws = |r: &Row| match r.ws.filter(|x| *x != 0.0) {
        Some(v) => json!(v),
        None => json!(0),
    };
    let points: Vec<Value> = fc
        .iter()
        .map(|r| json!({"h": hours(r.tm, t0), "xy": p(r.lon, r.lat), "ws": ws(r), "label": typhoon::time_text(r.tm), "strength": typhoon::strength(r.ws)}))
        .collect();
    let pos: Vec<Value> = frames.iter().map(|f| f["pos"].clone()).collect();
    json!({
        "title": format!("제{}호 태풍 '{}'", ty.typ, ty.name),
        "name_note": ty.rem,
        "issued": format!("{} 기상청 발표", (fc[0].an + Duration::hours(1)).format("%m.%d. %H:%M")),
        "sample": false,
        "W": w, "H": h, "base": base,
        "gn": p(CHANGWON.1, CHANGWON.0),
        "hours": hs, "gale": gale, "storm": storm, "dist": dist,
        "agree": null,
        "past": an.iter().map(|r| p(r.lon, r.lat)).collect::<Vec<_>>(),
        "agencies": [{"id": "kma", "name": "기상청(한국)", "color": "#D8261F",
                      "track": fc.iter().map(|r| p(r.lon, r.lat)).collect::<Vec<_>>(),
                      "points": points, "pos": pos}],
        "frames": frames, "cone": cone, "grid": grid, "zones": zones,
    })
}

/// 브리핑 자료(JSON 글) → HTML 한 파일 — 페이지(template/typhoon_brief/page.html)의 첫 `<script>` 앞에 자료를 넣는다(_브리핑쪽)
pub fn page(root: &Path, data_text: &str) -> Result<String, String> {
    serde_json::from_str::<Value>(data_text).map_err(|e| format!("브리핑 자료가 깨졌다: {e}"))?;
    let pg = std::fs::read_to_string(root.join("template/typhoon_brief/page.html"))
        .map_err(|e| format!("브리핑 페이지 못 읽음: {e}"))?;
    let pg = pg.replace("\r\n", "\n"); // 파이썬 텍스트 읽기와 같게 — 윈도 git(autocrlf)이 CRLF 로 꺼내 둔다
    let slot = format!(
        "<script type=\"application/json\" id=\"brief-data\">{}</script>\n",
        data_text.replace("</", "<\\/")
    );
    Ok(pg.replacen("<script>", &format!("{slot}<script>"), 1))
}

/// 태풍 4기관 브리핑 HTML — 진행 중인 태풍이 없으면 Err('현재 태풍이 없어서 만들 수 없습니다')
pub fn make(ctx: &mut Ctx, root: &Path, a: &TyphoonArgs) -> Result<String, String> {
    let t = climate::base_time(ctx);
    let ty = typhoon::pick(ctx, t, a.typ, a.any_state)?;
    let (an, fc, _) = typhoon::data(ctx, &ty, t)?;
    if fc.is_empty() {
        return Err(format!("제{}호 태풍 발표 자료가 없다", ty.typ));
    }
    let d = data(ctx, &ty, &an, &fc);
    page(root, &serde_json::to_string(&d).map_err(|e| e.to_string())?)
}

/// 파일 이름 '태풍4기관브리핑_13호_202608011200.html'
pub fn file_name(typ: u32, t: NaiveDateTime) -> String {
    format!("태풍4기관브리핑_{typ}호_{}.html", t.format("%Y%m%d%H%M"))
}

/// 샘플(가상 4기관 자료, template/typhoon_brief/sample.json) 브리핑 HTML — 태풍이 없을 때 [샘플 보기]
pub fn brief_sample(root: &Path) -> Result<String, String> {
    let s = std::fs::read_to_string(root.join("template/typhoon_brief/sample.json"))
        .map_err(|e| format!("샘플 자료 못 읽음: {e}"))?;
    page(root, &s)
}
