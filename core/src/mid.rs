//! 중기예보 — +4~+10 강수확률(보고서 칸은 강수가능성 낱말, rpos_grade — 단기 +1~+3 은 % 그대로) · 날씨(fct_afs_wl, 경남 11H20000) · 기온(fct_afs_wc, 창원 · 통영 · 거창 · 진주 4구역).
//! 파이썬 process_forecast_data_and_set_variables · process_temperature_data_and_set_variables · put_weather_fields(중기=True).
//!
//! - 날짜는 '기준일로부터 며칠'로 칸을 고른다(18시 발표는 +5 부터 — 그글피는 단기예보 몫).
//! - +4~+7 은 오전(1) · 오후(2)가 따로, MOD=A01(하루 한 줄)이면 두 칸에 같은 값. +8~+10 은 한 칸
//! - 날씨 글자: 오후(w2)에는 꼬리 `1`(글자 모드의 오래된 약속) — 단기예보로 채운 그글피는 집계라 꼬리 없음

use crate::{Ctx, Values, kma, short};
use chrono::{Duration, NaiveDate, NaiveDateTime, Timelike};
use regex::Regex;
use std::collections::BTreeMap;
use std::sync::LazyLock;

static PART: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#""[^"]*"|\S+"#).unwrap());

/// 기상청 표(둘째 줄이 머리) → 열 이름 · 행들(WF 는 따옴표 떼고 빈칸 '_')
fn table(text: &str) -> Option<(Vec<String>, Vec<Vec<String>>)> {
    let lines: Vec<&str> = text.trim().split('\n').collect();
    if lines.len() < 3 {
        return None;
    }
    let h = lines[1].trim();
    let heads: Vec<String> = h
        .strip_prefix('#')
        .unwrap_or(h)
        .split_whitespace()
        .map(String::from)
        .collect();
    let iwf = heads.iter().position(|x| x == "WF");
    let mut rows = vec![];
    for ln in &lines[2..] {
        let ln = ln.trim();
        if ln.is_empty() || ln.starts_with('#') {
            continue;
        }
        let mut p: Vec<String> = PART.find_iter(ln).map(|m| m.as_str().to_string()).collect();
        if p.len() < heads.len() {
            continue;
        }
        p.truncate(heads.len());
        if let Some(i) = iwf {
            p[i] = p[i].trim_matches('"').replace(' ', "_");
        }
        rows.push(p);
    }
    Some((heads, rows))
}

/// 발표 범위 — 기준 전날 06시 ~ 기준일 18시. ⚠️ tmfc1 · tmfc2 없이 부르면 apihub-pub 가 머리줄만 준다(2026-11-27 행망 · 개발 PC 둘 다 확인).
/// 파이썬 kma_data_processor._중기범위 와 같은 글(녹화 주소가 같아야 한다)
pub fn tmfc_range(base: NaiveDate) -> String {
    format!(
        "&tmfc1={}06&tmfc2={}18",
        (base - chrono::Duration::days(1)).format("%Y%m%d"),
        base.format("%Y%m%d")
    )
}

/// 2026-12 부터 중기예보(디지털중기예보)는 매일 18시 한 번 — 06시 발표가 없다.
/// 기준일 18시와 지금 중 이른 때까지 나온 마지막 18시 발표(18시 정각이 아직이면 전날 18시)
pub fn last18(base: NaiveDate, now: NaiveDateTime) -> Option<NaiveDateTime> {
    let end = base.and_hms_opt(18, 0, 0)?.min(now);
    let d = if end.hour() >= 18 {
        end.date()
    } else {
        end.date() - Duration::days(1)
    };
    d.and_hms_opt(18, 0, 0)
}

/// 물어볼 주소 차례 — ① 기준 전날 06시 ~ 기준일 18시(녹화 주소와 같게) ② 18시 전이면 끝을 지금 정시로
/// (기상청이 표 없이 '현재시간 이후의 자료는 제공되지 않으니…' 한 줄만 준다, 2026-12-11)
/// ③ 마지막 18시 발표만 · ④ 그 전날 18시 발표만 — 범위로 물어 빈 표가 와도 18시 판을 바로 짚는다(사용자 2026-12-14 '중기예보 못 받음')
fn mid_urls(ctx: &Ctx, base: NaiveDate, pre: &str) -> Vec<String> {
    let mut v = vec![format!("{pre}{}&authKey=", tmfc_range(base))];
    let one = |s: NaiveDateTime, e: NaiveDateTime| {
        format!(
            "{pre}&tmfc1={}&tmfc2={}&authKey=",
            s.format("%Y%m%d%H"),
            e.format("%Y%m%d%H")
        )
    };
    if let (Some(b18), Some(start)) = (
        base.and_hms_opt(18, 0, 0),
        (base - Duration::days(1)).and_hms_opt(6, 0, 0),
    ) {
        let end = b18.min(ctx.now);
        if end < b18 && end >= start {
            v.push(one(start, end));
        }
    }
    if let Some(l) = last18(base, ctx.now) {
        for t in [l, l - Duration::days(1)] {
            let u = one(t, t);
            if !v.contains(&u) {
                v.push(u);
            }
        }
    }
    v
}

/// 중기 표 받기 — [`mid_urls`] 차례로, 표 줄이 있는 첫 답. `pre` 는 주소의 앞부분(범위 앞까지)
fn get_mid(ctx: &mut Ctx, base: NaiveDate, pre: &str) -> Option<(Vec<String>, Vec<Vec<String>>)> {
    for url in mid_urls(ctx, base, pre) {
        if let Some(t) = kma::get_text(ctx.fetch, &url).and_then(|t| table(&t))
            && !t.1.is_empty()
        {
            return Some(t);
        }
    }
    None
}

/// 중기 원문 그대로(표 줄이 있는 것) — get_mid 와 같은 차례로 묻는다.
/// 상세기상전망보고 · 기상전망 표의 나흘째부터 기온(climate::forecast_temps)이 오후에 비던 것(사용자 2026-12-14)
pub fn mid_text(ctx: &mut Ctx, base: NaiveDate, pre: &str) -> Option<String> {
    let has_rows = |t: &str| {
        t.lines().any(|l| {
            !l.trim().is_empty() && !l.starts_with('#') && l.split_whitespace().count() >= 8
        })
    };
    for url in mid_urls(ctx, base, pre) {
        if let Some(t) = kma::get_text(ctx.fetch, &url).filter(|t| has_rows(t)) {
            return Some(t);
        }
    }
    None
}

/// 중기 원문에서 가장 늦은 발표(TM_FC, 둘째 열) — [기상 자료] 의 '디지털중기예보 … 발표'
pub fn text_issue(t: &str) -> Option<NaiveDateTime> {
    t.lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| l.split_whitespace().nth(1))
        .filter(|s| s.len() == 12 && s.bytes().all(|b| b.is_ascii_digit()))
        .max()
        .and_then(|s| NaiveDateTime::parse_from_str(s, "%Y%m%d%H%M").ok())
}

/// 범위로 부르면 발표 여럿이 온다 — 가장 늦은 발표(TM_FC) 줄만
fn latest_only(h: &[String], rows: Vec<Vec<String>>) -> Vec<Vec<String>> {
    let Some(i) = h.iter().position(|x| x == "TM_FC") else {
        return rows;
    };
    let Some(last) = rows.iter().map(|r| r[i].clone()).max() else {
        return rows;
    };
    rows.into_iter().filter(|r| r[i] == last).collect()
}

fn days_from(base: NaiveDate, tm_ef: &str) -> Option<i64> {
    NaiveDate::parse_from_str(tm_ef.get(..8)?, "%Y%m%d")
        .ok()
        .map(|d| (d - base).num_days())
}

pub struct Mid {
    /// '+4g1' 같은 칸 → 값(중기 낱말 · 강수확률 숫자 — 보고서 칸에는 강수가능성 낱말로, fill)
    pub gw: BTreeMap<String, String>,
    /// +4~+10 (최저, 최고)
    pub c: BTreeMap<i64, (String, String)>,
    /// 단기예보로 채운 날씨 칸(꼬리 없음)
    pub from_short: Vec<String>,
    /// 쓴 발표 시각(TM_FC — 못 받으면 빈 글)
    pub issue: String,
}

pub fn run(ctx: &mut Ctx) -> Mid {
    let mut m = Mid {
        gw: BTreeMap::new(),
        c: BTreeMap::new(),
        from_short: vec![],
        issue: String::new(),
    };
    let Some(base) = NaiveDate::parse_from_str(ctx.tm.get(..8).unwrap_or(""), "%Y%m%d").ok() else {
        return m;
    };
    // ── 강수확률 · 날씨 ──
    let pre = format!(
        "{}/api/typ01/url/fct_afs_wl.php?reg=11H20000&disp=0&help=0",
        kma::HOST
    );
    if let Some((h, rows)) = get_mid(ctx, base, &pre) {
        // 범위 안 가장 늦은 발표로 — 날짜는 TM_EF 로 맞추니 칸은 그대로 맞는다.
        // 2026-12 부터 중기예보는 18시 하루 한 번(06시 발표 없음) — 전날 18시 판을 쓰는 것이 보통이라 알리지 않는다
        let rows = latest_only(&h, rows);
        if let (Some(i), Some(r)) = (h.iter().position(|x| x == "TM_FC"), rows.first()) {
            m.issue = r.get(i).cloned().unwrap_or_default();
        }
        let col = |n: &str| h.iter().position(|x| x == n);
        // 강수 열 — RN_ST(강수확률 %). 기상청 중기예보 개편(2026-12) 뒤 이름이 바뀌었을 수 있어 RN 으로 시작하는 열도 본다
        let irn = col("RN_ST").or_else(|| h.iter().position(|x| x.starts_with("RN")));
        let (ief, imod, iwf) = (col("TM_EF"), col("MOD"), col("WF"));
        let mut any_rn = false;
        let n_rows = rows.len();
        let mut seen = std::collections::HashSet::new();
        for r in rows {
            if !seen.insert(r.clone()) {
                continue; // 같은 행 거듭(파이썬 seen_rows)
            }
            let Some(ief) = ief else { break };
            let tm = &r[ief];
            let Some(n) = days_from(base, tm) else {
                continue;
            };
            let names: Vec<String> = if (4..=7).contains(&n) {
                let halves: Vec<&str> = if imod.map(|i| r[i].as_str()) == Some("A01") {
                    vec!["1", "2"]
                } else if tm.get(8..10) == Some("00") {
                    vec!["1"]
                } else {
                    vec!["2"]
                };
                halves.iter().map(|h| format!("+{n}{{k}}{h}")).collect()
            } else if (8..=10).contains(&n) {
                vec![format!("+{n}{{k}}")]
            } else {
                continue;
            };
            let rn = irn.map(|i| r[i].clone()).unwrap_or_default();
            let wf = iwf
                .map(|i| r[i].trim_matches('"').trim().to_string())
                .unwrap_or_default();
            for name in names {
                if !rn.is_empty() && rn != "nan" && rn != "None" && rn != "-999" {
                    any_rn = true;
                    m.gw.insert(name.replace("{k}", "g"), rn.clone());
                }
                if !wf.is_empty() && wf != "nan" && wf != "None" {
                    m.gw.insert(name.replace("{k}", "w"), wf.clone());
                }
            }
        }
        if n_rows > 0 && !any_rn {
            crate::temps::push_note(format!(
                "중기예보 강수 칸이 비었다 — 기상청 fct_afs_wl 열: {}",
                h.join(" ")
            ));
        }
    }
    // ── 기온 — 4구역 합쳐 날마다 최저 중 가장 낮은 것 · 최고 중 가장 높은 것 ──
    let mut by_day: BTreeMap<String, (Vec<f64>, Vec<f64>)> = BTreeMap::new();
    let mut wc_heads: Vec<String> = vec![];
    for reg in ["11H20301", "11H20401", "11H20502", "11H20701"] {
        let pre = format!(
            "{}/api/typ01/url/fct_afs_wc.php?disp=0&help=0&reg={reg}",
            kma::HOST
        );
        let Some((h, rows)) = get_mid(ctx, base, &pre) else {
            wc_heads.push(format!("{reg} 응답 없음"));
            continue;
        };
        wc_heads.push(format!("{reg}: {}", h.join(" ")));
        let rows = latest_only(&h, rows);
        let col = |n: &str| h.iter().position(|x| x == n);
        let any = |ns: &[&str]| ns.iter().find_map(|n| col(n));
        // MIN · MAX — 개편 뒤 이름이 바뀌었을 수 있어 TA_MIN · TMN 따위도 본다
        let (Some(ief), imin, imax) = (
            col("TM_EF"),
            any(&["MIN", "TA_MIN", "TMN", "TMIN"]),
            any(&["MAX", "TA_MAX", "TMX", "TMAX"]),
        ) else {
            continue;
        };
        for r in rows {
            if r[ief].len() < 8 {
                continue;
            }
            let e = by_day.entry(r[ief][..8].to_string()).or_default();
            let num = |i: Option<usize>| {
                i.and_then(|i| {
                    let s = r[i].as_str();
                    if matches!(s, "" | "nan" | "-999" | "None") {
                        None
                    } else {
                        s.parse::<f64>().ok()
                    }
                })
                .filter(|v| *v > -50.0)
            };
            if let Some(v) = num(imin) {
                e.0.push(v);
            }
            if let Some(v) = num(imax) {
                e.1.push(v);
            }
        }
    }
    if by_day.values().all(|(a, b)| a.is_empty() && b.is_empty()) {
        crate::temps::push_note(format!(
            "중기예보 기온 칸이 비었다 — 기상청 fct_afs_wc 열: {}",
            wc_heads.join(" / ")
        ));
    }
    for (day, (mins, maxs)) in by_day {
        let Some(n) = days_from(base, &day) else {
            continue;
        };
        if !(4..=10).contains(&n) {
            continue;
        }
        let lo = if mins.is_empty() {
            "none".into()
        } else {
            (mins.iter().cloned().fold(f64::INFINITY, f64::min) as i64).to_string()
        };
        let hi = if maxs.is_empty() {
            "none".into()
        } else {
            (maxs.iter().cloned().fold(f64::NEG_INFINITY, f64::max) as i64).to_string()
        };
        m.c.insert(n, (lo, hi));
    }
    m
}

/// 그글피(+4)를 17시 단기예보로 덮기(파이썬 apply_short_term_plus4) — 단기예보가 그날을 담고 있을 때만
pub fn apply_plus4(m: &mut Mid, s: &short::Short) {
    let keys = ["+4w1", "+4w2", "+4g1", "+4g2"];
    for (i, k) in keys.iter().enumerate() {
        if let Some(v) = &s.plus4[i] {
            m.gw.insert((*k).into(), v.clone());
            if k.starts_with("+4w") {
                m.from_short.push((*k).into());
            }
        }
    }
    let e = m.c.entry(4).or_insert(("none".into(), "none".into()));
    if let Some(v) = &s.plus4[4] {
        e.0 = v.clone();
    }
    if let Some(v) = &s.plus4[5] {
        e.1 = v.clone();
    }
}

/// 중기 강수가능성 — 기상청 중기예보 개편(2026-12, 날씨누리 중기예보 범례)대로 강수확률(%)을 네 단계 낱말로.
/// 거의없음(20% 이하) · 조금(20~40%) · 보통(40~70%) · 높음(70% 이상). 10% 단위라 40 은 보통, 70 은 높음.
/// 숫자가 아니면(기상청이 낱말로 주기 시작하면) 그대로
pub fn rpos_grade(p: &str) -> String {
    let t = p.trim().trim_end_matches('%');
    match t.parse::<f64>() {
        Ok(x) if x <= 20.0 => "거의없음".into(),
        Ok(x) if x < 40.0 => "조금".into(),
        Ok(x) if x < 70.0 => "보통".into(),
        Ok(_) => "높음".into(),
        Err(_) => p.trim().replace(' ', ""),
    }
}

pub fn fill(m: &Mid, v: &mut Values) {
    let none = || "none".to_string();
    for n in 4..=10 {
        let halves: Vec<String> = if n <= 7 {
            vec!["1".into(), "2".into()]
        } else {
            vec![String::new()]
        };
        for h in halves {
            let g = m.gw.get(&format!("+{n}g{h}")).cloned().unwrap_or_else(none);
            v.insert(
                format!("+{n}g{h}"),
                if g == "none" { g } else { rpos_grade(&g) }, // 중기(+4~+10)는 강수가능성 낱말(개편 2026-12)
            );
            let wk = format!("+{n}w{h}");
            let w = m.gw.get(&wk).cloned().unwrap_or_else(none);
            let tail = w != "none" && wk.ends_with("w2") && !m.from_short.contains(&wk);
            v.insert(wk, if tail { format!("{w}1") } else { w });
        }
        let (lo, hi) = m.c.get(&n).cloned().unwrap_or_else(|| (none(), none()));
        v.insert(
            format!("+{n}c"),
            if lo != "none" && hi != "none" {
                format!("{lo}/{hi}℃")
            } else {
                none()
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 디지털중기예보는 18시 하루 한 번 — 06시 보고는 전날 18시, 18시가 지나면 그날 18시(기준일 18시 넘지 않게)
    #[test]
    fn 마지막_18시_발표() {
        let d = |s: &str| NaiveDateTime::parse_from_str(s, "%Y%m%d%H%M").unwrap();
        let base = NaiveDate::from_ymd_opt(2026, 12, 14).unwrap();
        assert_eq!(last18(base, d("202612140630")), Some(d("202612131800")));
        assert_eq!(last18(base, d("202612141809")), Some(d("202612141800")));
        assert_eq!(last18(base, d("202612160900")), Some(d("202612141800")));
        let t = "#START7777\n# REG_ID TM_FC TM_EF\n11H20000 202612131800 202612180000 A02\n11H20000 202612121800 202612170000 A02\n";
        assert_eq!(text_issue(t), Some(d("202612131800")));
    }

    /// 18시 전 — 기준일 18시까지로 부르면 거절 한 줄, 지금 정시까지로 다시 부르면 전날 18시 발표(2026-12-11 14시 응답 모양)
    struct Kma(Vec<String>);
    impl crate::Fetch for Kma {
        fn get(&mut self, url: &str) -> Result<Vec<u8>, String> {
            self.0.push(url.to_string());
            if url.contains("tmfc2=2026121118") {
                return Ok("#START7777\n# 현재시간 이후의 자료는 제공되지 않으니 tmfc2의 입력값을 확인해 주시기 바랍니다.\n".into());
            }
            assert!(url.contains("tmfc1=2026121006&tmfc2=2026121114"), "{url}");
            let body = if url.contains("fct_afs_wl") {
                "#START7777\n# REG_ID TM_FC TM_EF MOD STN C SKY PRE CONF WF RN_ST\n\
                 11H20000 202612101800 202612150000 A02 11 1 WB01 WB00 \"\" \"맑음\" 10\n\
                 11H20000 202612101800 202612151200 A02 11 1 WB01 WB00 \"\" \"맑음\" 10\n\
                 11H20000 202612101800 202612160000 A02 11 1 WB03 WB00 \"\" \"구름많음\" 10\n\
                 11H20000 202612101800 202612161200 A02 11 1 WB04 WB01 \"\" \"흐리고 비\" 60\n\
                 11H20000 202612101800 202612180000 A01 11 1 WB03 WB00 \"\" \"구름많음\" 10\n"
            } else {
                "#START7777\n# REG_ID TM_FC TM_EF MOD STN C MIN MAX MIN_L MIN_H MAX_L MAX_H\n\
                 11H20301 202612101800 202612150000 A01 155 3 4 10 2 5 9 11\n\
                 11H20301 202612101800 202612160000 A01 155 3 4 11 2 5 9 12\n"
            };
            Ok(body.as_bytes().to_vec())
        }
    }

    #[test]
    fn 열여덟시_전에는_지금까지로_다시_불러_전날_18시_발표로() {
        let mut f = Kma(vec![]);
        let mut ctx = Ctx {
            tm: "202612111300".into(),
            now: NaiveDate::from_ymd_opt(2026, 12, 11)
                .unwrap()
                .and_hms_opt(14, 11, 0)
                .unwrap(),
            kind: crate::Kind::Weather,
            fetch: &mut f,
        };
        crate::temps::take_notes();
        let m = run(&mut ctx);
        assert_eq!(m.gw.get("+4g1").map(String::as_str), Some("10"));
        assert_eq!(m.gw.get("+5g2").map(String::as_str), Some("60"));
        assert_eq!(m.gw.get("+7g1").map(String::as_str), Some("10"));
        assert_eq!(m.gw.get("+7g2").map(String::as_str), Some("10"));
        assert_eq!(m.gw.get("+5w2").map(String::as_str), Some("흐리고_비"));
        assert_eq!(m.c.get(&4), Some(&("4".to_string(), "10".to_string())));
        assert_eq!(m.c.get(&5), Some(&("4".to_string(), "11".to_string())));
        // 18시 하루 한 번(06시 발표 없음) — 전날 18시 판은 보통이라 알리지 않는다
        assert!(
            !crate::temps::take_notes()
                .iter()
                .any(|n| n.contains("전날 18시 발표"))
        );
    }

    #[test]
    fn 원문도_열여덟시_전에는_지금까지로() {
        let mut f = Kma(vec![]);
        let mut ctx = Ctx {
            tm: "202612111300".into(),
            now: NaiveDate::from_ymd_opt(2026, 12, 11)
                .unwrap()
                .and_hms_opt(14, 11, 0)
                .unwrap(),
            kind: crate::Kind::Weather,
            fetch: &mut f,
        };
        let base = NaiveDate::from_ymd_opt(2026, 12, 11).unwrap();
        let t = mid_text(
            &mut ctx,
            base,
            "https://x/api/typ01/url/fct_afs_wc.php?reg=",
        )
        .unwrap();
        assert!(t.contains("11H20301 202612101800 202612150000"));
        assert_eq!(f.0.len(), 2);
    }

    #[test]
    fn 강수가능성_네_단계() {
        for (p, w) in [
            ("0", "거의없음"),
            ("20", "거의없음"),
            ("30", "조금"),
            ("40", "보통"),
            ("60", "보통"),
            ("70", "높음"),
            ("100", "높음"),
            ("30%", "조금"),
            ("보통", "보통"),
            ("거의 없음", "거의없음"),
        ] {
            assert_eq!(rpos_grade(p), w, "{p}");
        }
    }
}
