//! 받아 둔 실제 게시판 쪽으로 글 · 첨부 고르기 — WEB_DIR=… cargo test --test web_real -- --ignored
use chrono::NaiveDate;
use jaenan_reports::web::{Src, file_url, post_url};

#[test]
#[ignore]
fn 실제_쪽() {
    let d = std::path::PathBuf::from(std::env::var("WEB_DIR").unwrap());
    let r = |n: &str| std::fs::read_to_string(d.join(n)).unwrap();
    let day = NaiveDate::from_ymd_opt(2026, 12, 12).unwrap();
    let p = post_url(Src::Fire, &r("gnfire.html"), day).unwrap();
    println!("소방 글 {p}");
    println!(
        "소방 첨부 {:?}",
        file_url(Src::Fire, &r("g1.html")).unwrap()
    );
    let p = post_url(
        Src::Mois,
        &r("mois.html"),
        NaiveDate::from_ymd_opt(2026, 12, 11).unwrap(),
    )
    .unwrap();
    println!("행안부 글 {p}");
    let f = file_url(Src::Mois, &r("m1.html")).unwrap();
    println!("행안부 첨부 {f:?}");
    assert!(f.1.ends_with(".hwpx"));
}
