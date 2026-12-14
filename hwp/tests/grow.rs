//! 미리보기 — 표 안 표가 글로 커지면 바깥 칸도 늘어난다(`Doc::reflow_nested`, 사용자 2026-12-14)

use jaenan_hwp::Doc;
use std::path::PathBuf;

/// SVG 글자 줄 — (y, 그 줄 글)
fn lines(svg: &str) -> Vec<(i64, String)> {
    let mut m: std::collections::BTreeMap<i64, String> = Default::default();
    for part in svg.split("<text").skip(1) {
        let Some(he) = part.find('>') else { continue };
        let head = &part[..he];
        let Some(yi) = head.find(" y=\"") else {
            continue;
        };
        let ys = &head[yi + 4..];
        let y: f64 = ys[..ys.find('"').unwrap_or(0)].parse().unwrap_or(0.0);
        let body = &part[he + 1..];
        m.entry(y.round() as i64)
            .or_default()
            .push_str(&body[..body.find("</text>").unwrap_or(0)]);
    }
    m.into_iter().collect()
}

fn info_y(d: &Doc) -> i64 {
    lines(&d.page_svg(0).unwrap())
        .into_iter()
        .find(|(_, s)| s.replace(' ', "").contains("기상정보"))
        .map(|x| x.0)
        .expect("[기상정보] 줄")
}

#[test]
fn 표_안_표가_커지면_바깥_칸도_늘어난다() {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../template/서버/재난상황과/02_일일상황보고.template");
    let mut d = Doc::open_path(&p).unwrap();
    let y0 = info_y(&d);
    let long =
        "대체로 흐림. 내일 아침까지 비. 오늘 오후 서부내륙 가끔 비. 밤까지 도내 곳에 따라 빗방울. "
            .repeat(4);
    d.fill("동네예보 통보문1", &long).unwrap();
    assert_eq!(
        info_y(&d),
        y0,
        "rhwp 는 바깥 칸을 다시 짜지 않는다(이 시험이 깨지면 reflow_nested 가 필요 없어진 것)"
    );
    assert!(d.reflow_nested().unwrap() > 0);
    let y1 = info_y(&d);
    assert!(y1 > y0 + 50, "[기상정보]가 내려가야 한다: {y0} → {y1}");
    // 글은 그대로
    assert!(
        d.all_lines()
            .iter()
            .any(|l| l.contains("밤까지 도내 곳에 따라 빗방울"))
    );
}

#[test]
fn 글상자도_글에_맞춰_늘어나_아래_본문이_밀린다() {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../template/서버/재난상황과/02_일일상황보고.template");
    let mut d = Doc::open_path(&p).unwrap();
    let y = |d: &Doc, k: &str| {
        lines(&d.page_svg(0).unwrap())
            .into_iter()
            .find(|(_, s)| s.replace(' ', "").contains(k))
            .map(|x| x.0)
            .unwrap()
    };
    let below0 = y(&d, "재난안전상황관리");
    d.fill(
        "동네예보 통보문1",
        &"대체로 흐림. 내일 아침까지 비. 오늘 오후 서부내륙 가끔 비. ".repeat(6),
    )
    .unwrap();
    d.reflow_nested().unwrap();
    assert_eq!(
        y(&d, "재난안전상황관리"),
        below0,
        "글상자는 저장 크기 그대로"
    );
    assert_eq!(d.fit_text_boxes().unwrap(), 1, "날씨 글상자 하나");
    let below1 = y(&d, "재난안전상황관리");
    assert!(
        below1 > below0 + 100,
        "아래 본문이 밀려야 한다: {below0} → {below1}"
    );
    assert_eq!(d.fit_text_boxes().unwrap(), 0, "이미 맞으면 그대로");
}
