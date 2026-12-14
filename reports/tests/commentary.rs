//! 상세기상전망보고 분포도 — 날씨해설 그림(강수지역 + 기온 분포도 한 장)에서 기온 마디만 잘라 내는지.
//! 녹화(fixtures/jobs/winter5_202611261700.json.gz)의 그림만 쓴다 — 바깥 서비스는 부르지 않는다.
//!
//!   cargo test -p jaenan-reports --test commentary

use base64::Engine;
use jaenan_reports::{climate, put};
use serde_json::Value;
use std::io::Read;
use std::path::PathBuf;

const PNG_URL: &str =
    "https://www.weather.go.kr/w/repositary/image/wrn_img/fax_wcmt_202611261630_159_52_1.png";
const ALT: &str = "모레 예상 강수지역 분포도 및 내일~모레 예상 기온 분포도";

/// 녹화한 해설 그림(845×497 — 위 강수지역 · 아래 기온)
fn recorded_png() -> Vec<u8> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut s = String::new();
    flate2::read::GzDecoder::new(
        std::fs::File::open(root.join("fixtures/jobs/winter5_202611261700.json.gz")).unwrap(),
    )
    .read_to_string(&mut s)
    .unwrap();
    let rec: Value = serde_json::from_str(&s).unwrap();
    base64::engine::general_purpose::STANDARD
        .decode(rec["http"][PNG_URL][0]["body"].as_str().unwrap())
        .unwrap()
}

/// PNG 가로 · 세로(IHDR 16..24 바이트)
fn size(png: &[u8]) -> (u32, u32) {
    assert_eq!(&png[1..4], b"PNG");
    let be = |b: &[u8]| u32::from_be_bytes([b[0], b[1], b[2], b[3]]);
    (be(&png[16..20]), be(&png[20..24]))
}

#[test]
fn sections_of_recorded_commentary() {
    let png = recorded_png();
    assert_eq!(size(&png), (845, 497));
    let secs = put::header_sections(&png).unwrap();
    // 남색 머리띠 둘: '모레(28일) 예상 강수지역 분포도'(2~33줄) · '내일(27일) ~ 모레(28일) 예상 기온 분포도'(246~276줄)
    assert_eq!(secs, vec![(2, 246), (246, 485)]);
}

#[test]
fn temp_section_is_cut_out() {
    let png = recorded_png();
    let t = climate::commentary_temp(&png, Some(ALT)).expect("기온 마디");
    // 가로 그대로 · 세로는 기온 마디(246..485)와 위아래 2픽셀 여백
    assert_eq!(size(&t), (845, 243));
    // 기온 마디 하나만 있는 그림이면 그대로
    assert_eq!(
        climate::commentary_temp(&t, Some("내일~모레 예상 기온 분포도")),
        Some(t.clone())
    );
}

/// 새벽 글은 차례가 거꾸로다 — '오늘~모레 예상 기온 및 내일 예상 강수지역 분포도'(앱 샘플 winter5_202512260900 의 목록).
/// 녹화 그림의 두 마디를 뒤바꿔 붙여 본다
#[test]
fn temp_first_layout() {
    let png = recorded_png();
    let im = image::load_from_memory(&png).unwrap().to_rgb8();
    let (w, h) = im.dimensions();
    let (rain, temp) = ((0, 246), (246, h));
    let mut flip = image::RgbImage::new(w, h);
    let mut y = 0;
    for (a, b) in [temp, rain] {
        for yy in a..b {
            for x in 0..w {
                flip.put_pixel(x, y, *im.get_pixel(x, yy));
            }
            y += 1;
        }
    }
    let mut flipped = vec![];
    flip.write_to(
        &mut std::io::Cursor::new(&mut flipped),
        image::ImageFormat::Png,
    )
    .unwrap();
    let alt = "오늘~모레 예상 기온 및 내일 예상 강수지역 분포도";
    let t = climate::commentary_temp(&flipped, Some(alt)).expect("기온 마디");
    let want = climate::commentary_temp(&png, Some(ALT)).unwrap();
    // 위 마디(기온) — 원래 꼴에서 자른 것과 같은 그림. 머리띠가 맨 위라 위 여백 2줄이 없다
    assert_eq!(size(&t), (845, 241));
    let (a, b) = (
        image::load_from_memory(&t).unwrap().to_rgb8(),
        image::load_from_memory(&want).unwrap().to_rgb8(),
    );
    for yy in 0..a.height() {
        for x in 0..a.width() {
            assert_eq!(a.get_pixel(x, yy), b.get_pixel(x, yy + 2), "({x},{yy})");
        }
    }
}

#[test]
fn no_temp_means_no_picture() {
    let png = recorded_png();
    // 설명이 없으면(목록에 안 보인 앞 글) 차례를 몰라 가르지 않는다
    assert_eq!(climate::commentary_temp(&png, None), None);
    // 설명에 기온이 없으면 강수 그림을 대신 넣지 않는다
    assert_eq!(
        climate::commentary_temp(&png, Some("모레 예상 강수지역 분포도")),
        None
    );
    // 설명과 마디 수가 다르면 어느 마디가 기온인지 모른다
    assert_eq!(
        climate::commentary_temp(
            &png,
            Some("모레 예상 강수지역 분포도 및 예상 적설 분포도 및 내일~모레 예상 기온 분포도")
        ),
        None
    );
    // 읽을 수 없는 그림
    assert_eq!(climate::commentary_temp(b"not a png", Some(ALT)), None);
}
