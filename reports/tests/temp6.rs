//! 상세기상전망보고 기온 분포도 6칸 — 칸 차례 · 물어볼 발표 · 한 장 합성(바깥 서비스는 부르지 않는다)
//!
//!   cargo test -p jaenan-reports --test temp6

use chrono::{NaiveDate, NaiveDateTime};
use jaenan_reports::climate;

fn at(s: &str) -> NaiveDateTime {
    NaiveDateTime::parse_from_str(s, "%Y%m%d%H%M").unwrap()
}

#[test]
fn 칸_여섯_오늘부터_최저_최고() {
    let v = climate::temp6_cells(NaiveDate::from_ymd_opt(2026, 12, 30).unwrap());
    let t: Vec<&str> = v.iter().map(|x| x.3.as_str()).collect();
    assert_eq!(
        t,
        [
            "30일 최저기온",
            "30일 최고기온",
            "31일 최저기온",
            "31일 최고기온",
            "1일 최저기온",
            "1일 최고기온"
        ]
    );
    assert_eq!(v[0].1, "TMN");
    assert_eq!(v[0].2, at("202612300600"));
    assert_eq!(v[1].1, "TMX");
    assert_eq!(v[1].2, at("202612301500"));
}

#[test]
fn 지난_최저는_그날_새벽_발표로() {
    let d = NaiveDate::from_ymd_opt(2026, 12, 14).unwrap();
    // 11시 발표면 오늘 06시 최저는 없다 — 02시 · 전날 23시 발표도 묻는다
    assert_eq!(
        climate::temp6_issues(at("202612141100"), d),
        [at("202612141100"), at("202612140200"), at("202612132300")]
    );
    // 02시 발표가 가장 새 것이면 겹치지 않게
    assert_eq!(
        climate::temp6_issues(at("202612140200"), d),
        [at("202612140200"), at("202612132300")]
    );
}

#[test]
fn 한_장으로_합친다() {
    let mut png = vec![];
    image::RgbImage::from_pixel(600, 1034, image::Rgb([200, 50, 50]))
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .unwrap();
    let cells: Vec<(String, Option<Vec<u8>>)> = (0..6)
        .map(|i| (format!("칸{i}"), (i != 3).then(|| png.clone())))
        .collect();
    let out = climate::temp6_image(
        &cells,
        "오늘(14일) ~ 모레(16일) 예상 기온 분포도 (11시 발표)",
    )
    .unwrap();
    let im = image::load_from_memory(&out).unwrap();
    assert_eq!(im.width(), 160 * 6 + 1);
    assert!(im.height() > 26 + 160); // 머리띠 + 칸 + 범례
    // 가로로 긴 한 장 — 상세기상전망 칸(약 170×47mm)에 비율대로 들어간다
    assert!(im.width() as f64 / im.height() as f64 > 2.5);
}
