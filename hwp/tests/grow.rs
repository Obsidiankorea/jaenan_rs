//! 미리보기 — 표 안 표가 글로 커지면 바깥 칸도 늘어난다(`Doc::reflow_nested`, 사용자 2026-12-14) · 글상자는 rhwp 가 키운다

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
    // rhwp(포크 6f51e03e6a~)는 글상자 속 표가 자라면 글상자를 직접 키우고 아래 본문을 민다
    let grown = y(&d, "재난안전상황관리");
    assert!(
        grown > below0 + 100,
        "rhwp 가 글상자를 키워 아래 본문을 밀어야 한다: {below0} → {grown}"
    );
    // fit_text_boxes 는 남겨 둔 우회 — 저장 줄로 잰 높이에 맞출 뿐, 아래 본문은 밀린 채
    assert!(d.fit_text_boxes().unwrap() <= 1, "날씨 글상자 하나까지");
    let below1 = y(&d, "재난안전상황관리");
    assert!(
        below1 > below0 + 100,
        "아래 본문이 밀려 있어야 한다: {below0} → {below1}"
    );
    assert_eq!(d.fit_text_boxes().unwrap(), 0, "이미 맞으면 그대로");
}

#[test]
fn 글상자가_자라_쪽이_늘어도_다듬기는_자기_여백을_되돌리지_않는다() {
    // 채운 뒤 쪽을 아직 안 나눈 채 tidy 가 쪽 수를 재면, 다듬기 편집 뒤 늘어난 쪽(글상자가 자란 것)을
    // 다듬기 탓으로 보고 쪽 머리 상자 여백을 되돌렸다
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../template/서버/재난상황과/02_일일상황보고.template");
    let mut d = Doc::open_path(&p).unwrap();
    d.fill(
        "동네예보 통보문1",
        &"대체로 흐림. 내일 아침까지 비. 오늘 오후 서부내륙 가끔 비. ".repeat(6),
    )
    .unwrap();
    let log = d.tidy(&jaenan_hwp::Tidy::default()).unwrap();
    assert_eq!(
        log.title_padded, 1,
        "쪽 머리 상자 여백은 남아야 한다: {log:?}"
    );
    assert!(!log.gaps_reverted, "{log:?}");
}
