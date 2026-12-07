//! 자연재난과 · 풍수해 보고서가 같이 쓰는 도구 — 파이썬 `plugins/_natural_report.py` · `emergency/regions.py` 의 일부.
//! (특보 현황 행 · 구역 조각 글자 · 시각 글 · 그림 받기 · 단기예보 발표 고르기)

use crate::{Ctx, SIGUN, alerts, kma};
use chrono::{Duration, NaiveDateTime, Timelike};
use std::collections::BTreeMap;

pub const API: &str = "https://apihub-pub.kma.go.kr/api";
/// 특보 차례(보고서 표 · 글) — _natural_report.특보순서
pub const ORDER: [&str; 13] = [
    "호우",
    "태풍",
    "강풍",
    "풍랑",
    "대설",
    "해일",
    "지진해일",
    "한파",
    "폭염",
    "건조",
    "황사",
    "안개",
    "열대야",
];
const SEA: [&str; 5] = ["바다", "해상", "연안", "근해", "먼바다"];

/// 특보 현황 한 줄
#[derive(Clone, Debug)]
pub struct Row {
    pub wrn: String,
    /// '주의보' · '경보'(예비특보는 넣지 않는다)
    pub lvl: String,
    pub reg_id: String,
    /// 세부구역명(합천중부 · 고성 · 남해동부안쪽먼바다)
    pub name: String,
    pub tm_fc: String,
    pub tm_ef: String,
}

/// 'YYYYMMDD…' 여러 꼴 → 시각(_natural_report.시각풀기)
pub fn parse_time(s: &str) -> Option<NaiveDateTime> {
    let mut d: String = s.chars().filter(|c| c.is_ascii_digit()).collect();
    match d.len() {
        n if n >= 12 => d.truncate(12),
        10 => d.push_str("00"),
        8 => d.push_str("0000"),
        _ => return None,
    }
    NaiveDateTime::parse_from_str(&d, "%Y%m%d%H%M").ok()
}

/// '10.18. 22:40'
pub fn short_time(t: NaiveDateTime) -> String {
    use chrono::Datelike;
    format!("{}.{}. {}", t.month(), t.day(), t.format("%H:%M"))
}

/// 세부구역명(wrg.세부구역명) — 해상 그대로, 고성은 부모 시군, 그 밖은 시 · 군 글자만 뺀다
pub fn detail_name(up: &str, reg: &str) -> String {
    if SEA.iter().any(|k| reg.contains(k)) {
        return reg.to_string();
    }
    let parent = alerts::sigun_of(up, reg);
    if parent == "고성" {
        return parent;
    }
    reg.replace('시', "").replace('군', "")
}

/// 그 시각 경남 발효 현황 → {(특보, 수준코드, 구역코드): 행} (차례 유지 위해 BTreeMap 대신 Vec). 조회 실패면 None
pub fn status(ctx: &mut Ctx, tm: &str) -> Option<Vec<Row>> {
    let url =
        |t: &str| format!("{API}/typ01/url/wrn_now_data.php?fe=f&tm={t}&disp=0&help=0&authKey=");
    let text = kma::get_text(ctx.fetch, &url(tm))?;
    let mut lines = alerts::data_lines(&text);
    for (before, keys) in alerts::pending(&lines, tm) {
        if let Some(t) = kma::get_text(ctx.fetch, &url(&before)) {
            lines.extend(alerts::restore(&alerts::data_lines(&t), &keys, tm));
        }
    }
    let mut seen = std::collections::HashSet::new();
    let mut out = vec![];
    for l in lines {
        let v: Vec<String> = l
            .trim_end_matches('=')
            .split(',')
            .map(|x| x.trim().to_string())
            .collect();
        if v.len() < 9 {
            continue;
        }
        let lvl = match v[7].as_str() {
            "주의" => "주의보",
            "경보" => "경보",
            _ => continue,
        };
        if !alerts::is_gn(&v[1], &v[3]) {
            continue;
        }
        if seen.insert((v[6].clone(), v[7].clone(), v[2].clone())) {
            out.push(Row {
                wrn: v[6].clone(),
                lvl: lvl.into(),
                reg_id: v[2].clone(),
                name: detail_name(&v[1], &v[3]),
                tm_fc: v[4].clone(),
                tm_ef: v[5].clone(),
            });
        }
    }
    Some(out)
}

/// 구역 목록 → 조각 [(글자, 윗첨자)] — 시군 관제순, 세부구역은 윗첨자로 접기(전 구역이면 시군명만), 해상은 뒤에(regions._region_runs)
pub fn region_runs(details: &[String], sep: &str) -> Vec<(String, bool)> {
    let mut buckets: BTreeMap<usize, (String, Vec<String>)> = BTreeMap::new();
    let mut extra: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut extra_order: Vec<String> = vec![];
    let mut seas = vec![];
    for d in details {
        if SEA.iter().any(|k| d.contains(k)) {
            seas.push(d.clone());
            continue;
        }
        match SIGUN.iter().position(|c| d.starts_with(c)) {
            Some(i) => {
                let e = buckets.entry(i).or_insert((SIGUN[i].to_string(), vec![]));
                let sub = &d[SIGUN[i].len()..];
                if !sub.is_empty() {
                    e.1.push(sub.to_string());
                }
            }
            None => {
                if !extra.contains_key(d) {
                    extra_order.push(d.clone());
                }
                extra.entry(d.clone()).or_default();
            }
        }
    }
    let mut runs = vec![];
    let mut first = true;
    let push = |runs: &mut Vec<(String, bool)>, t: &str, first: &mut bool| {
        runs.push((format!("{}{t}", if *first { "" } else { sep }), false));
        *first = false;
    };
    for (_, (sg, subs)) in buckets {
        push(&mut runs, &sg, &mut first);
        let f = alerts::fold_subs_for_pub(&sg, &subs);
        if !f.is_empty() {
            runs.push((f, true));
        }
    }
    for e in extra_order {
        push(&mut runs, &e, &mut first); // 시군이 아닌 이름(관제순 밖) — 999 차례, 나온 차례
    }
    for s in seas {
        push(&mut runs, &s, &mut first);
    }
    runs
}

pub fn runs_plain(r: &[(String, bool)]) -> String {
    r.iter().map(|x| x.0.as_str()).collect()
}

/// 기준 시각에 나와 있던 가장 최근 단기예보 발표(KST 02 · 05 · … · 23시), 발표 뒤 15분은 아직 없다고 본다
pub fn latest_short_issue(t: NaiveDateTime) -> NaiveDateTime {
    let mut t = (t - Duration::minutes(15))
        .with_minute(0)
        .unwrap()
        .with_second(0)
        .unwrap();
    while t.hour() % 3 != 2 {
        t -= Duration::hours(1);
    }
    t
}

/// 칸 끝 시각 → '23일 21~24시'(자정은 앞날 24시로)
pub fn three_hour_title(end: NaiveDateTime) -> String {
    use chrono::Datelike;
    let st = end - Duration::hours(3);
    let eh = if end.hour() == 0 { 24 } else { end.hour() };
    format!("{}일 {:02}~{:02}시", st.day(), st.hour(), eh)
}

/// 그림 바이트인가(PNG · JPEG · GIF) — 파이썬은 Content-Type 이 image 로 시작하나를 본다
pub fn is_image(b: &[u8]) -> bool {
    b.starts_with(b"\x89PNG") || b.starts_with(&[0xFF, 0xD8, 0xFF]) || b.starts_with(b"GIF8")
}

/// 그림을 받는다 — 자료 없는 시각은 작은 빈 그림이 와서 크기로 거른다(_natural_report._받아두기, 최소 3000바이트)
pub fn fetch_image(ctx: &mut Ctx, url: &str, min: usize) -> Option<Vec<u8>> {
    ctx.fetch
        .get(url)
        .ok()
        .filter(|b| b.len() >= min && is_image(b))
}

/// 레이더 전국(확대 없음)
pub const RADAR_ALL: &str = "zoom_level=0&zoom_x=0000000&zoom_y=0000000";

/// 레이더 합성 그림 주소(_natural_report.레이더주소)
pub fn radar_url(tm: &str, query: &str, zoom: &str) -> String {
    format!(
        "{API}/typ03/cgi/rdr/nph-rdr_cmp1_img?tm={tm}&{query}&color=C4&aws=0&map=HR&grid=2&legend=1&size=600&itv=5&{zoom}&gov=&authKey="
    )
}
