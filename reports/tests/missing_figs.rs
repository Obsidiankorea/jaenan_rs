//! 자료를 뺀 녹화 — 그림(종합 · 예측 · 움짤 · 특보 지도 · 분포도)과 긴급상황보고가 못 받은 것을 '없음' · '0' 으로 쓰지 않는지.
//! 녹화(fixtures/jobs)에서 주소를 골라 빼고 끝까지 만든다. 그림은 target/pics/miss_*.png 에 두고 눈으로도 본다.
//!
//!   cargo test -p jaenan-reports --test missing_figs -- --nocapture

use base64::Engine;
use jaenan_core::{Ctx, Fetch, Kind, temps};
use jaenan_hwp::Doc;
use jaenan_reports::{alert_img, climate, emergency, nature, quick};
use serde_json::Value;
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};

struct Replay(HashMap<String, Vec<Value>>);
impl Fetch for Replay {
    fn get(&mut self, url: &str) -> Result<Vec<u8>, String> {
        let q = self.0.get_mut(url).ok_or("녹화에 없는 주소")?;
        let x = if q.len() > 1 {
            q.remove(0)
        } else {
            q[0].clone()
        };
        if x["status"].as_i64() != Some(200) {
            return Err(format!("HTTP {}", x["status"]));
        }
        base64::engine::general_purpose::STANDARD
            .decode(x["body"].as_str().unwrap_or(""))
            .map_err(|e| e.to_string())
    }
}

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..")
}

/// 녹화 name 에서 drop 이 참인 주소를 빼고 만든다 → (결과, 알림 줄)
fn run<T>(
    name: &str,
    drop: impl Fn(&str) -> bool,
    make: impl FnOnce(&mut Ctx) -> T,
) -> (T, Vec<String>) {
    let mut s = String::new();
    let f = std::fs::File::open(root().join(format!("fixtures/jobs/{name}_202611261700.json.gz")));
    flate2::read::GzDecoder::new(f.unwrap())
        .read_to_string(&mut s)
        .unwrap();
    let rec: Value = serde_json::from_str(&s).unwrap();
    let mut f = Replay(
        rec["http"]
            .as_object()
            .unwrap()
            .iter()
            .filter(|(k, _)| !drop(k))
            .map(|(k, v)| (k.clone(), v.as_array().unwrap().clone()))
            .collect(),
    );
    let mut ctx = Ctx {
        tm: rec["tm"].as_str().unwrap().into(),
        now: chrono::NaiveDateTime::parse_from_str(
            rec["now"].as_str().unwrap(),
            "%Y-%m-%dT%H:%M:%S",
        )
        .unwrap(),
        kind: Kind::Weather,
        fetch: &mut f,
    };
    temps::take_notes();
    let out = make(&mut ctx);
    let notes = temps::take_notes();
    println!("== {name}: {notes:?}");
    (out, notes)
}

fn save(name: &str, b: &[u8]) {
    let d = root().join("target/pics");
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join(format!("miss_{name}")), b).unwrap();
}
fn rgb(b: &[u8]) -> image::RgbImage {
    image::load_from_memory(b).unwrap().to_rgb8()
}
/// 네모(x0, y0, x1, y1) 안의 빨간 점 수
fn reds(im: &image::RgbImage, [x0, y0, x1, y1]: [u32; 4]) -> usize {
    (y0..y1.min(im.height()))
        .flat_map(|y| (x0..x1.min(im.width())).map(move |x| (x, y)))
        .filter(|(x, y)| {
            let [r, g, b] = im.get_pixel(*x, *y).0;
            r > 190 && g < 110 && b < 110
        })
        .count()
}
/// 두 그림의 네모 안이 다른가
fn differs(a: &image::RgbImage, b: &image::RgbImage, [x0, y0, x1, y1]: [u32; 4]) -> bool {
    (y0..y1).any(|y| (x0..x1).any(|x| a.get_pixel(x, y) != b.get_pixel(x, y)))
}
fn has(notes: &[String], t: &str) -> bool {
    notes.iter().any(|n| n.contains(t))
}
const VSRT: &str = "nph-dfs_vsrt_grd";
/// 선행 h 시(tmef)의 초단기예측 격자
fn grid_at(u: &str, h: &str) -> bool {
    u.contains(VSRT) && u.contains(&format!("&tmef=20261126{h}00&"))
}

// ── 강수현황 종합 ─────────────────────────────────────────────────────────

const ALERT: [u32; 4] = [40, 140, 1040, 230];
const TILE_1H: [u32; 4] = [380, 300, 700, 436];
const TILE_FC: [u32; 4] = [724, 256, 1043, 436];

fn combo(name: &str, drop: impl Fn(&str) -> bool) -> (image::RgbImage, Vec<String>) {
    let (r, notes) = run("combo", drop, |c| {
        quick::combo(c, &root(), &quick::ComboArgs::default())
    });
    let v = r.unwrap();
    save(&format!("combo_{name}.png"), &v[0].1);
    (rgb(&v[0].1), notes)
}

#[test]
fn 종합_정상이면_알림도_빨간_글도_없다() {
    let (im, notes) = combo("ok", |_| false);
    assert!(notes.is_empty(), "{notes:?}");
    assert_eq!(reds(&im, [0, 0, 1080, 2340]), 0);
}

#[test]
fn 종합_특보를_못_받으면_없음이라_쓰지_않는다() {
    let (ok, _) = combo("ok1", |_| false);
    let (im, notes) = combo("alert", |u| u.contains("wrn_now_data"));
    assert!(reds(&im, ALERT) > 200, "특보 칸에 빨간 글");
    assert!(has(&notes, "특보 조회 실패"), "{notes:?}");
    // 배치는 그대로 — 특보 칸 말고는 같은 그림
    assert!(!differs(&ok, &im, [0, 240, 1080, 2340]));
}

/// 매분자료에서 홀수 번호 지점을 빼는 받기
struct Half<'a>(&'a mut dyn Fetch);
impl Fetch for Half<'_> {
    fn get(&mut self, url: &str) -> Result<Vec<u8>, String> {
        let b = self.0.get(url)?;
        if !url.contains("nph-aws2_min") {
            return Ok(b);
        }
        let keep = |l: &&[u8]| {
            let s = String::from_utf8_lossy(l);
            let stn = s
                .split([',', ' '])
                .filter(|x| !x.is_empty())
                .nth(1)
                .and_then(|x| x.parse::<i64>().ok());
            stn.is_none_or(|n| n % 2 == 0)
        };
        let l: Vec<&[u8]> = b.split(|c| *c == b'\n').filter(keep).collect();
        Ok(l.join(&b'\n'))
    }
}

#[test]
fn 종합_매분자료를_못_받으면_0_이_아니다() {
    let (ok, _) = combo("ok2", |_| false);
    let (im, notes) = combo("min", |u| u.contains("nph-aws2_min"));
    assert!(has(&notes, "매분자료"), "{notes:?}");
    assert!(differs(&ok, &im, TILE_1H), "1시간 타일이 '0' 그대로");
    // 지점 몇 곳만 — 타일에 몇 곳인지 적는다
    let (r, _) = run(
        "combo",
        |_| false,
        |c| {
            let mut f = Half(&mut *c.fetch);
            let mut c = Ctx {
                tm: c.tm.clone(),
                now: c.now,
                kind: c.kind,
                fetch: &mut f,
            };
            quick::combo(&mut c, &root(), &quick::ComboArgs::default())
        },
    );
    let half = r.unwrap();
    save("combo_min_half.png", &half[0].1);
    assert!(differs(&ok, &rgb(&half[0].1), TILE_1H), "못 받은 지점 수");
}

/// 매분자료에서 이 지점들의 줄을 빼는 받기
struct Few<'a>(&'a mut dyn Fetch, &'a [&'a str]);
impl Fetch for Few<'_> {
    fn get(&mut self, url: &str) -> Result<Vec<u8>, String> {
        let b = self.0.get(url)?;
        if !url.contains("nph-aws2_min") {
            return Ok(b);
        }
        let l: Vec<&[u8]> = b
            .split(|c| *c == b'\n')
            .filter(|l| {
                let s = String::from_utf8_lossy(l);
                let stn = s.split([',', ' ']).filter(|x| !x.is_empty()).nth(1);
                stn.is_none_or(|n| !self.1.contains(&n))
            })
            .collect();
        Ok(l.join(&b'\n'))
    }
}

/// 두어 곳이 쉬는 것은 거의 늘 있는 일 — 그림에는 적지 않고 로그 줄로만
#[test]
fn 종합_매분자료_두어_곳은_그림에_적지_않는다() {
    let (ok, _) = combo("ok5", |_| false);
    // 비가 없던 대표지점 둘(양산 257 · 의령 263)
    let ((few, logs), notes) = run(
        "combo",
        |_| false,
        |c| {
            let mut f = Few(&mut *c.fetch, &["257", "263"]);
            let mut c = Ctx {
                tm: c.tm.clone(),
                now: c.now,
                kind: c.kind,
                fetch: &mut f,
            };
            let r = quick::combo(&mut c, &root(), &quick::ComboArgs::default()).unwrap();
            (r, temps::take_logs())
        },
    );
    assert!(!differs(&ok, &rgb(&few[0].1), TILE_1H), "{logs:?}");
    assert!(
        has(&logs, "2곳은 못 받음") && notes.is_empty(),
        "{logs:?} {notes:?}"
    );
}

/// 강수 조각 하나를 못 받음 — 합은 하한이다. 그림만 받은 사람도 알게 빨간 글 · '이상'
#[test]
fn 종합_강수_조각을_못_받으면_그림에_적는다() {
    const TILE_NOW: [u32; 4] = [40, 256, 355, 436];
    const HEAD: [u32; 4] = [400, 440, 1040, 520];
    let (ok, _) = combo("ok6", |_| false);
    assert_eq!(reds(&ok, HEAD), 0);
    let (im, notes) = combo("rain_part", |u| {
        u.contains("awsh.php?var=RN&tm=202611261300")
    });
    assert!(has(&notes, "강수 자료 일부"), "{notes:?}");
    assert!(reds(&im, HEAD) > 200, "기간 자리에 빨간 글");
    assert!(differs(&ok, &im, TILE_NOW), "'이상' · '일부 받지 못함'");
    // 통째로 못 받음 — 자료가 '없다'가 아니다
    let (r, _) = run(
        "combo",
        |u| u.contains("awsh.php") || u.contains("nph-aws2_min"),
        |c| quick::combo(c, &root(), &quick::ComboArgs::default()),
    );
    assert_eq!(r.err().as_deref(), Some("강수 자료를 받지 못했습니다"));
}

/// 움짤 지도 한 장을 못 받음 — 장을 건너뛰지 않고 그 시각에 못 받았다고 적은 장을 넣는다
#[test]
fn 움짤_지도를_못_받으면_그_장에_적는다() {
    use image::AnimationDecoder;
    let frames = |drop: &dyn Fn(&str) -> bool| {
        let (r, notes) = run("gif", drop, |c| quick::gif(c, &root()));
        let f: Vec<image::RgbImage> =
            image::codecs::gif::GifDecoder::new(std::io::Cursor::new(r.unwrap().1))
                .unwrap()
                .into_frames()
                .map(|f| image::DynamicImage::ImageRgba8(f.unwrap().into_buffer()).to_rgb8())
                .collect();
        (f, notes)
    };
    let (ok, notes) = frames(&|_| false);
    assert!(notes.is_empty(), "{notes:?}");
    let (f, notes) =
        frames(&|u| u.contains("nph-dfs_vsrt_ana2") && u.contains("tm_ef=202611262000"));
    assert_eq!((ok.len(), f.len()), (6, 6));
    assert!(
        has(&notes, "움짤 지도 6장 중 1장(20:00)을 받지 못함"),
        "{notes:?}"
    );
    let (w, h) = f[2].dimensions();
    assert!(reds(&f[2], [0, h / 4, w, h / 2]) > 100);
    let mut png = std::io::Cursor::new(vec![]);
    f[2].write_to(&mut png, image::ImageFormat::Png).unwrap();
    save("gif_map.png", &png.into_inner());
}

#[test]
fn 종합_예측을_일부만_또는_통째로_못_받으면() {
    let (ok, _) = combo("ok3", |_| false);
    let (im, notes) = combo("fc_part", |u| grid_at(u, "20") || grid_at(u, "23"));
    assert!(
        has(&notes, "6시간 중 2시간 받지 못함(20시 · 23시)"),
        "{notes:?}"
    );
    assert!(differs(&ok, &im, TILE_FC));
    // 남은 시간이 마르면 — '비 올 시군 없음' 만 쓰지 않는다(빨간 글)
    let wet = |u: &str| ["20", "21", "22"].iter().any(|h| grid_at(u, h));
    let (im, notes) = combo("fc_dry", wet);
    assert!(has(&notes, "6시간 중 3시간 받지 못함"), "{notes:?}");
    assert!(reds(&im, [40, 460, 1040, 1000]) > 200);
    let (im, notes) = combo("fc_all", |u| u.contains(VSRT));
    assert!(has(&notes, "초단기예측을 받지 못함"), "{notes:?}");
    assert!(reds(&im, [40, 460, 1040, 1000]) > 200, "앞으로 구획의 글");
    // 사람이 끈 것은 못 받은 것이 아니다
    let a = quick::ComboArgs {
        fc_hours: 0,
        ..Default::default()
    };
    let (r, notes) = run("combo", |_| false, |c| quick::combo(c, &root(), &a));
    let off = r.unwrap();
    save("combo_fc_off.png", &off[0].1);
    assert!(notes.is_empty(), "{notes:?}");
    assert!(differs(&rgb(&off[0].1), &im, TILE_FC), "끔 ≠ 못 받음");
}

// ── 예측 표 · 움짤 ────────────────────────────────────────────────────────

#[test]
fn 예측_못_받은_시간은_0_이_아니라_없음() {
    let table = |c: &mut Ctx| emergency::forecast_table(c, &root(), 60, 6.0, c.now);
    let ok = run("combo", |_| false, table).0.unwrap();
    assert!(ok.missed.is_empty() && ok.missed_text().is_none());
    assert!(ok.points.iter().all(|p| p.2.iter().all(|v| v.is_some())));
    let f = run("combo", |u| grid_at(u, "20"), table).0.unwrap();
    assert_eq!(f.missed, [3]);
    assert!(
        f.points
            .iter()
            .all(|p| p.2[2].is_none() && p.2[1].is_some())
    );
    let sum = |v: &[f64]| v.iter().sum::<f64>();
    assert!(sum(&f.totals) < sum(&ok.totals));
    assert!(run("combo", |u| u.contains(VSRT), table).0.is_none());
}

#[test]
fn 예측_그림_일부_시간() {
    for (name, drop) in [("part", "19"), ("dry", "20")] {
        let (r, notes) = run(
            "forecast",
            |u| grid_at(u, drop),
            |c| quick::forecast(c, &root(), 3),
        );
        save(&format!("forecast_{name}.png"), &r.unwrap().1);
        assert!(has(&notes, "3시간 중 1시간 받지 못함"), "{notes:?}");
    }
}

#[test]
fn 움짤_일부_시간() {
    use image::AnimationDecoder;
    for (name, dry) in [("part", false), ("dry", true)] {
        let (r, notes) = run(
            "gif",
            |u| grid_at(u, "20") || dry && (grid_at(u, "21") || grid_at(u, "22")),
            |c| quick::gif(c, &root()),
        );
        let g = r.unwrap().1;
        assert!(has(&notes, "받지 못함(20시"), "{notes:?}");
        let f = image::codecs::gif::GifDecoder::new(std::io::Cursor::new(g))
            .unwrap()
            .into_frames()
            .nth(2)
            .unwrap()
            .unwrap();
        let mut png = std::io::Cursor::new(vec![]);
        f.into_buffer()
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        save(&format!("gif_{name}.png"), &png.into_inner());
    }
}

// ── 특보 지도 ─────────────────────────────────────────────────────────────

fn mosaic(name: &str, drop: impl Fn(&str) -> bool) -> (image::RgbImage, Vec<String>) {
    let a = alert_img::AlertImgArgs {
        wrn: "R,W,C,D".split(',').map(String::from).collect(),
        only_active: false,
        ..Default::default()
    };
    let (r, notes) = run("alert", drop, |c| {
        alert_img::make(c, &a, &mut vec![]).unwrap().unwrap().png
    });
    save(&format!("alert_{name}.png"), &r);
    (rgb(&r), notes)
}

#[test]
fn 특보_지도_목록이나_지도를_못_받으면() {
    let (ok, notes) = mosaic("ok", |_| false);
    assert!(notes.is_empty(), "{notes:?}");
    // 목록만 — 지도 넷마다 빨간 글, 크기는 그대로
    let (im, notes) = mosaic("list", |u| u.contains("wrn_now_data"));
    assert_eq!(im.dimensions(), ok.dimensions());
    assert!(has(&notes, "지역 목록을 받지 못함"), "{notes:?}");
    for (x, y) in [(0, 430), (393, 430), (0, 885), (393, 885)] {
        assert!(reds(&im, [x, y, x + 390, y + 24]) > 100, "{x},{y}");
    }
    // 지도 둘 — 맨 아래에 한 줄
    let (im, notes) = mosaic("maps", |u| u.contains("&wrn=R&") || u.contains("&wrn=W&"));
    assert!(
        has(&notes, "특보 지도를 받지 못함(호우 · 강풍)"),
        "{notes:?}"
    );
    let h = im.height();
    assert!(reds(&im, [0, h - 32, im.width(), h]) > 200);
}

// ── 긴급상황보고 ──────────────────────────────────────────────────────────

fn env() -> climate::Env {
    climate::Env {
        root: root(),
        logo: None,
    }
}
/// 만든 문서의 (누름틀 {이름: 값}, 글 전부)
fn read(out: &Path) -> (HashMap<String, String>, String) {
    let d = Doc::open_path(out).unwrap();
    let f = d.snapshot()["fields"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| {
            let s = |i: usize| v[i].as_str().unwrap_or("").to_string();
            (s(0), s(1))
        })
        .collect();
    let t = format!("{}\n{}", d.all_lines().join("\n"), d.snapshot()["tables"]);
    (f, t)
}
fn out_of(name: &str) -> PathBuf {
    let d = root().join("target/jobs");
    std::fs::create_dir_all(&d).unwrap();
    d.join(format!("miss_{name}.rs.hwpx"))
}

/// 머리 글상자 제목의 i 번째 글자 크기(1/100pt)
fn title_size(out: &Path, i: usize) -> i64 {
    let mut d = Doc::open_path(out).unwrap();
    let t = d.tables().remove(0);
    let path = [(t.control, 1, 0), (0, 0, 0)];
    let p = d
        .core
        .get_cell_char_properties_at_by_path(t.section, t.para, &path, i)
        .unwrap();
    serde_json::from_str::<Value>(&p).unwrap()["fontSize"]
        .as_i64()
        .unwrap()
}

#[test]
fn 긴급보고_못_받은_예측과_특보() {
    let make = |name: &str, forecast: bool, drop: &dyn Fn(&str) -> bool| {
        let a = emergency::ReportArgs {
            forecast,
            ..Default::default()
        };
        let out = out_of(&format!("report_{name}"));
        let (r, notes) = run("report", drop, |c| emergency::report(c, &env(), &a, &out));
        r.unwrap();
        // 제목은 그대로 18pt, 붙인 시각은 12pt — 18pt 로는 글상자를 넘어 아랫줄이 잘린다
        assert_eq!((title_size(&out, 0), title_size(&out, 16)), (1800, 1200));
        let (f, t) = read(&out);
        (f["표_예측_text"].clone(), f["표_특보"].clone(), t, notes)
    };
    let (fc, _, text, notes) = make("ok", true, &|_| false);
    assert!(fc.ends_with("10분 간격"), "{fc}");
    assert!(notes.is_empty(), "{notes:?}");
    assert!(
        text.contains("긴급 기상특보에 따른 상황보고(11.26. 17:00 기준)"),
        "{text}"
    );
    let (fc, al, text, notes) = make("fail", true, &|u| {
        u.contains(VSRT) || u.contains("wrn_now_data")
    });
    assert_eq!(fc, "받지 못함 — 직접 확인");
    assert_eq!(al, "※ 특보 조회 실패 — 날씨누리에서 확인");
    assert!(!text.contains("읍면동"), "예측 표는 지운다");
    assert_eq!(notes.len(), 2, "{notes:?}");
    let (fc, _, _, notes) = make("off", false, &|_| false);
    assert_eq!(fc, "넣지 않음");
    assert!(notes.is_empty(), "{notes:?}");
}

/// 6시간(20분 칸 18개) 가운데 두 시간을 못 받은 표 — 비 오는 시각은 종합 녹화에 있어 그것으로
#[test]
fn 긴급보고_예측_일부_시간() {
    for (name, hours, drop) in [
        ("part", 6.0, ["19", "23"]),
        ("dry", 3.0, ["20", "20"]),
        ("hour", 6.0, ["18", "20"]),
    ] {
        let a = emergency::ReportArgs {
            fc_hours: hours,
            interval: if name == "hour" { 60 } else { 10 },
            ..Default::default()
        };
        let out = out_of(&format!("report_{name}"));
        let (r, notes) = run(
            "combo",
            |u| drop.iter().any(|h| grid_at(u, h)),
            |c| {
                // 이 녹화의 특보는 '지금'(tm=) 것뿐이라 특보는 조회 실패로 나온다 — 여기서는 예측만 본다
                c.tm = "202611261720".into();
                emergency::report(c, &env(), &a, &out)
            },
        );
        r.unwrap();
        let (f, text) = read(&out);
        println!("{name}: {}\n{text}", f["표_예측_text"]);
        assert!(f["표_예측_text"].contains("받지 못함"), "{f:?}");
        assert!(text.contains("받지 못함"), "{text}");
        assert!(!text.contains("예측 강수 없음"), "{text}");
        assert!(has(&notes, "초단기예측"), "{notes:?}");
    }
}

// ── 분포도 ────────────────────────────────────────────────────────────────

fn shrt(u: &str) -> bool {
    u.contains("nph-dfs_shrt_ana_5d")
}

#[test]
fn 분포도를_하나도_못_받으면_글로() {
    let t = climate::TitleArgs::default;
    let check = |name: &str, make: &dyn Fn(&mut Ctx, &Path)| {
        let out = out_of(name);
        let (_, notes) = run(name, shrt, |c| make(c, &out));
        let (_, text) = read(&out);
        assert!(text.contains("분포도를 받지 못함"), "{name}: {text}");
        assert!(has(&notes, "한 칸도 받지 못함"), "{name}: {notes:?}");
        assert_eq!(
            notes.iter().filter(|n| n.contains("분포도")).count(),
            1,
            "같은 까닭은 한 줄: {notes:?}"
        );
    };
    check("snow", &|c, o| {
        let b = climate::snow(c, &env(), &t(), o).unwrap();
        assert_eq!(b[1].at, "받지 못함");
    });
    check("outlook", &|c, o| {
        climate::outlook(c, &env(), &t(), o).unwrap()
    });
    check("rainfc", &|c, o| {
        let a = climate::RainFcArgs {
            title: None,
            start: None,
            end: None,
            view: Default::default(),
        };
        climate::rainfc(c, &env(), &a, o).unwrap()
    });
    check("nature", &|c, o| {
        let b = nature::nature(c, &env(), &Default::default(), o).unwrap();
        assert!(b.iter().all(|x| !x.name.contains("분포도")), "{b:?}");
    });
    check("meeting", &|c, o| {
        nature::meeting(c, &env(), &Default::default(), o).unwrap();
    });
}

#[test]
fn 분포도_일부_칸만_못_받으면_그_칸에() {
    let end = chrono::NaiveDate::from_ymd_opt(2026, 11, 26)
        .unwrap()
        .and_hms_opt(17, 0, 0)
        .unwrap();
    let map = |drop: &dyn Fn(&str) -> bool| {
        let ((png, _), notes) = run("outlook", drop, |c| {
            climate::dist_map(c, end, "R06", "3", 3)
        });
        (png.unwrap(), notes)
    };
    let (ok, notes) = map(&|_| false);
    assert!(notes.is_empty(), "정상 녹화: {notes:?}");
    // 26일 17시 — 지난 칸 다섯(00~15시), 앞으로 19칸 가운데 27일 03 · 06시까지의 두 칸
    let lost =
        |u: &str| shrt(u) && (u.contains("&tm_ef=2026112703") || u.contains("&tm_ef=2026112706"));
    let (png, notes) = map(&lost);
    save("dist_part.png", &png);
    assert!(has(&notes, "19칸 중 2칸을 받지 못함"), "{notes:?}");
    let (a, b) = (rgb(&ok), rgb(&png));
    assert_eq!(a.dimensions(), b.dimensions());
    let row = b.height() / 3;
    assert!(
        !differs(&a, &b, [0, 0, 1200, row]),
        "지난 칸 · 받은 칸은 그대로"
    );
    assert!(reds(&b, [0, row, 300, 2 * row]) > 50, "못 받은 두 칸에 글");
}

/// 16시 현재기온 분포도만 더 주는 받기
struct Ta<'a>(&'a mut dyn Fetch, Vec<u8>);
impl Fetch for Ta<'_> {
    fn get(&mut self, url: &str) -> Result<Vec<u8>, String> {
        if url.contains("nph-sfc_obs_img?tm=202611261600&obs=ta&") {
            return Ok(self.1.clone());
        }
        self.0.get(url)
    }
}

#[test]
fn 상세전망_예상_기온_그림을_못_받으면() {
    let gone = |u: &str| shrt(u) || u.contains("fax_wcmt_");
    let make = |name: &str, drop: &dyn Fn(&str) -> bool| {
        let out = out_of(name);
        let (_, notes) = run("winter5", drop, |c| {
            climate::winter5(c, &env(), &climate::TitleArgs::default(), &out).unwrap()
        });
        (read(&out).0["분포기준"].clone(), notes)
    };
    let (at, notes) = make("winter5_ok", &|_| false);
    assert!(at.ends_with("발표") && notes.is_empty(), "{at} {notes:?}");
    // 이 녹화에는 현재기온 분포도가 없어 그림 칸도 빈다
    let (at, notes) = make("winter5", &gone);
    assert_eq!(at, "받지 못함 — 직접 확인");
    assert_eq!(notes.len(), 1, "{notes:?}");
    // 현재 기온 그림이라도 있으면 — 17시 것은 아직이고 16시 것을 받은 때. 실제로 넣은 그림의 시각을 적는다
    let out = out_of("winter5_now");
    let (_, notes) = run("winter5", gone, |c| {
        // 아무 그림이나 — 크기(3000바이트 이상)와 꼴만 본다
        let im = image::RgbImage::from_fn(600, 600, |x, y| {
            image::Rgb([(x * y % 251) as u8, (x % 256) as u8, (y % 256) as u8])
        });
        let mut png = std::io::Cursor::new(vec![]);
        im.write_to(&mut png, image::ImageFormat::Png).unwrap();
        let mut f = Ta(&mut *c.fetch, png.into_inner());
        let mut c = Ctx {
            tm: c.tm.clone(),
            now: c.now,
            kind: c.kind,
            fetch: &mut f,
        };
        climate::winter5(&mut c, &env(), &climate::TitleArgs::default(), &out).unwrap()
    });
    assert_eq!(
        read(&out).0["분포기준"],
        "현재 기온 11.26. 16:00 관측(예상 그림을 받지 못함)"
    );
    assert_eq!(notes.len(), 1, "{notes:?}");
}
