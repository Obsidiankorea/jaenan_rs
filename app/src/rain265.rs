//! 스방 265개소 다우지점 · 기상청 지점 대조 — 스방 프로그램(bangjae) `bangjae.py` 의 `시간값들` · `일누적줄` · `_시군정규` ·
//! `방재시스템.시간강우` · `다우지점` · `지점명부` · `기상청지점인가` 그대로(받기는 [`crate::bangjae`] 몫, 여기는 받은 JSON 만 다룬다).
//!
//! - 자료: 스방 [보고서 › 시간강우량] `GET /dt096/list?orgCode=&rtuMbdy=total&toDate=YYYYMMDD&toTime=23` — 하루씩.
//!   지점마다 `gubun='시간'`(그 한 시간 값) · `gubun='일'`(00시부터 누적) 두 줄. toTime=23 이면 times00=00시 … times23=23시.
//!   스방의 'h시' 강우량은 h:00~h:59 다(기상청은 (h-1)~h 시를 h시로 적는다 — 한 시간 어긋난다).
//! - 지점은 장치코드(lnk_id)로 가른다 — 3자리 = 기상청(53), 4자리 = 경상남도(212). 이름은 겹칠 수 있다(같은 시군이면 번호를 붙인다).
//! - 경남 지점은 시간 줄 00시 칸이 늘 비어 온다 → 일누적 줄로 메운다(01시와 이어질 때만 — 00시가 전날 총량을 이월하는 날이 있다).
//!
//! rhwp 에 기대지 않는다(serde_json · chrono 만) — rhwp 를 빌드 못 하는 PC 에서도 이 몫만 떼어 시험할 수 있게.

use chrono::{Duration, NaiveDate, NaiveDateTime, Timelike};
use serde_json::Value;
use std::collections::HashMap;

/// 경남 18 시군(관제 차례) — dt096 시군 표기를 맞추는 데 쓴다
pub const SIGUN: [&str; 18] = [
    "창원시",
    "진주시",
    "통영시",
    "사천시",
    "김해시",
    "밀양시",
    "거제시",
    "양산시",
    "의령군",
    "함안군",
    "창녕군",
    "고성군",
    "남해군",
    "하동군",
    "산청군",
    "함양군",
    "거창군",
    "합천군",
];

/// 기상청 지점 대조 — 스방 값과 기상청 AWS 값이 이만큼(mm) 넘게 벌어지면 '다른 곳'.
/// 스방 'h시' 는 h:00~h:59 라 끝 시각 쪽 한 시간이 어긋난다 — 0.1 단위 반올림 차이 · 그 어긋남으로 알림이 쏟아지지 않게 1mm
pub const DIFF_MM: f64 = 1.0;

/// dt096 시군 표기를 하나로 — 기상청(kma) '거제시', 경상남도(gnd) '거제'(`_시군정규`)
pub fn sigun_norm(s: &str) -> String {
    let s = s.trim();
    if SIGUN.contains(&s) {
        return s.to_string();
    }
    SIGUN
        .iter()
        .find(|x| x.strip_suffix(['시', '군']) == Some(s))
        .map(|x| x.to_string())
        .unwrap_or_else(|| s.to_string())
}

/// 강우량 글 → mm(`_수`) — 수가 아니면 None, 음수(누적계 보정)는 0(스방 화면도 0 으로 찍는다)
fn num(v: Option<&Value>) -> Option<f64> {
    let v = v?;
    let f = v
        .as_f64()
        .or_else(|| v.as_str().and_then(|s| s.trim().parse::<f64>().ok()))?;
    f.is_finite().then_some(f.max(0.0))
}

fn round1(x: f64) -> f64 {
    (x * 10.0).round() / 10.0
}

/// 장치코드 — 글로도 수로도 온다
fn code_of(r: &Value) -> String {
    match r.get("lnk_id") {
        Some(Value::String(s)) => s.trim().to_string(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

fn gubun(r: &Value) -> &str {
    r.get("gubun").and_then(|v| v.as_str()).unwrap_or("")
}

/// 지점 하나의 하루치 시간강우량 24칸(`시간값들`). 빈 칸은 같은 지점의 일누적 줄로 메운다 —
/// 00시는 01시와 이어질 때만(일누적01 − 일누적00 = 시간01), 이어지지 않으면 이월한 날이라 비워 둔다.
/// 이월한 날은 시간 01시 칸도 비어 오는데, 01시에 리셋됐으니 그 값은 일누적01 그대로다
pub fn hour_vals(hour: &Value, day: Option<&Value>) -> [Option<f64>; 24] {
    let mut v = [None; 24];
    for (h, x) in v.iter_mut().enumerate() {
        *x = num(hour.get(format!("times{h:02}")));
    }
    let Some(day) = day else { return v };
    let d: Vec<Option<f64>> = (0..24)
        .map(|h| num(day.get(format!("times{h:02}"))))
        .collect();
    for h in 0..24 {
        if v[h].is_some() {
            continue;
        }
        if h == 0 {
            let (Some(d0), Some(d1)) = (d[0], d[1]) else {
                continue;
            };
            if d1 < d0 {
                continue; // 01시가 줄었다 → 00시가 전날 총량을 이월했다
            }
            if let Some(v1) = v[1]
                && ((d1 - d0) - v1).abs() > 0.05
            {
                continue; // 01시와 안 이어진다 → 이월이다
            }
            v[0] = Some(d0);
        } else if let (Some(a), Some(b)) = (d[h - 1], d[h]) {
            if b >= a {
                v[h] = Some(round1(b - a));
            } else if h == 1 {
                v[1] = Some(b); // 00시 이월 → 01시에 리셋 → 01시 값 = 일누적01
            }
        }
    }
    v
}

/// 스방 지점 하나의 기간 강우
#[derive(Clone, Debug, PartialEq)]
pub struct Point {
    /// 시군(시 · 군 붙은 이름 — '거창군')
    pub sigun: String,
    /// 보고서에 쓰는 이름 — 같은 시군에 같은 이름이 둘이면 둘째부터 번호('화개2' — 기상청 지점이 이름을 그대로 갖는다)
    pub name: String,
    /// 스방이 준 이름 그대로(list3 화면 다우지점과 맞출 때)
    pub orig: String,
    /// 장치코드(lnk_id)
    pub code: String,
    /// 기상청 지점인가(장치코드 3자리)
    pub kma: bool,
    /// 기간 합 mm(0.1 반올림)
    pub sum: f64,
    /// 가장 많이 온 한 시간 mm
    pub max: f64,
}

/// 기간에 든 날들 — 시작일부터 끝 날까지
pub fn days(st: NaiveDateTime, en: NaiveDateTime) -> Vec<NaiveDate> {
    let (a, b) = if st <= en { (st, en) } else { (en, st) };
    let mut out = vec![];
    let mut d = a.date();
    while d <= b.date() {
        out.push(d);
        d += Duration::days(1);
    }
    out
}

/// 하루치 dt096 응답들 → 지점별 기간 합(`방재시스템.시간강우`). 첫날은 st 시부터, 끝 날은 en 시까지(스방 [강우/강풍] 화면 toTime 처럼 그 시 칸까지 넣는다).
/// 기간 합 → 최대시우량 내림차순(같으면 처음 본 차례)
pub fn points(raw: &[(NaiveDate, Vec<Value>)], st: NaiveDateTime, en: NaiveDateTime) -> Vec<Point> {
    let (st, en) = if st <= en { (st, en) } else { (en, st) };
    let mut order: Vec<String> = vec![];
    let mut acc: HashMap<String, Point> = HashMap::new();
    for (day, rows) in raw {
        if *day < st.date() || *day > en.date() {
            continue;
        }
        let first = if *day == st.date() {
            st.hour() as usize
        } else {
            0
        };
        let last = if *day == en.date() {
            en.hour() as usize
        } else {
            23
        };
        let daily: HashMap<String, &Value> = rows
            .iter()
            .filter(|r| gubun(r) == "일")
            .map(|r| (code_of(r), r))
            .collect();
        for r in rows.iter().filter(|r| gubun(r) == "시간") {
            let code = code_of(r);
            if code.is_empty() {
                continue;
            }
            let p = acc.entry(code.clone()).or_insert_with(|| {
                order.push(code.clone());
                let orig = r
                    .get("rtu_name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_string();
                Point {
                    sigun: sigun_norm(r.get("org_name").and_then(|v| v.as_str()).unwrap_or("")),
                    name: orig.clone(),
                    orig,
                    kma: code.len() <= 3,
                    code: code.clone(),
                    sum: 0.0,
                    max: 0.0,
                }
            });
            let vals = hour_vals(r, daily.get(&code).copied());
            for x in vals[first..=last].iter().flatten() {
                p.sum += x;
                if *x > p.max {
                    p.max = *x;
                }
            }
        }
    }
    // 같은 시군 · 같은 이름에 장치코드가 여럿이면 둘째부터 번호 — 숫자 차례(3자리 기상청이 이름을 그대로)
    let mut same: HashMap<(String, String), Vec<String>> = HashMap::new();
    for c in &order {
        let p = &acc[c];
        same.entry((p.sigun.clone(), p.orig.clone()))
            .or_default()
            .push(c.clone());
    }
    for codes in same.values_mut().filter(|c| c.len() > 1) {
        codes.sort_by(|a, b| (a.len(), a).cmp(&(b.len(), b)));
        for (i, c) in codes.iter().enumerate().skip(1) {
            if let Some(p) = acc.get_mut(c) {
                p.name = format!("{}{}", p.orig, i + 1);
            }
        }
    }
    let mut out: Vec<Point> = order
        .iter()
        .filter_map(|c| acc.remove(c))
        .map(|mut p| {
            p.sum = round1(p.sum);
            p.max = round1(p.max);
            p
        })
        .collect();
    out.sort_by(|a, b| {
        (b.sum, b.max)
            .partial_cmp(&(a.sum, a.max))
            .unwrap_or(std::cmp::Ordering::Equal)
    }); // 안정 정렬
    out
}

/// [다우지점] 칸 — 비 온 지점(합 > 0)만, 많이 온 차례로 시군당 per · 모두 total [(mm, 시군, 지점)]
/// (`방재시스템.다우지점(시군당, 개수)` — 기상청 길 `rtable::top_stations` 와 같은 꼴)
pub fn top(pts: &[Point], per: usize, total: usize) -> Vec<(f64, String, String)> {
    let mut cnt: HashMap<&str, usize> = HashMap::new();
    let mut out = vec![];
    for p in pts.iter().filter(|p| p.sum > 0.0) {
        let c = cnt.entry(p.sigun.as_str()).or_default();
        if *c >= per.max(1) {
            continue;
        }
        *c += 1;
        out.push((p.sum, p.sigun.clone(), p.name.clone()));
        if out.len() >= total {
            break;
        }
    }
    out
}

/// 보고서에 넣은 지점(시군 · 이름 · 값) → 스방 지점. 같은 이름이 여럿이면(기상청 · 경남이 같은 자리를 따로 잡은 '송백' 처럼)
/// 기간 합이 그 값에 가장 가까운 곳(`지점명부` 는 이름만으로 골라 마지막 것을 썼다 — 이름이 겹치면 틀렸다)
pub fn find<'a>(pts: &'a [Point], sigun: &str, name: &str, v: f64) -> Option<&'a Point> {
    let sg = sigun_norm(sigun);
    let name = name.trim();
    pts.iter()
        .filter(|p| p.sigun == sg && (p.name == name || p.orig == name))
        .min_by(|a, b| {
            ((a.sum - v).abs(), a.name != name)
                .partial_cmp(&((b.sum - v).abs(), b.name != name))
                .unwrap_or(std::cmp::Ordering::Equal)
        })
}

/// 기상청 지점 대조 한 곳
#[derive(Clone, Debug, PartialEq)]
pub struct Check {
    pub sigun: String,
    pub name: String,
    /// 기상청 지점번호(장치코드)
    pub stn: u32,
    /// 보고서에 넣은 스방 값
    pub bang: f64,
    /// 같은 기간 기상청 AWS 값 — 못 받으면 None
    pub kma: Option<f64>,
}

impl Check {
    /// 스방 값이 기상청과 [`DIFF_MM`] 넘게 다른가(기상청 값을 못 받았으면 모른다 — false)
    pub fn differs(&self) -> bool {
        self.kma
            .is_some_and(|k| (self.bang - k).abs() >= DIFF_MM - 1e-9)
    }
}

/// 보고서에 넣은 지점 중 기상청 지점인 것 — [(지점 정보, 기상청 지점번호)]. 기상청 값은 부르는 쪽이 채운다([`Check::kma`])
pub fn kma_picks(picks: &[(f64, String, String)], pts: &[Point]) -> Vec<Check> {
    picks
        .iter()
        .filter_map(|(v, sg, name)| {
            let p = find(pts, sg, name, *v)?;
            let stn = p.code.parse::<u32>().ok().filter(|_| p.kma)?;
            Some(Check {
                sigun: sigun_norm(sg),
                name: name.clone(),
                stn,
                bang: *v,
                kma: None,
            })
        })
        .collect()
}

/// 다른 곳 알림 한 줄 — '하동 화개 8.5mm(기상청 AWS 7.0mm)'
pub fn diff_text(c: &Check) -> String {
    format!(
        "{} {} {:.1}mm(기상청 AWS {:.1}mm)",
        c.sigun.chars().take(2).collect::<String>(),
        c.name,
        c.bang,
        c.kma.unwrap_or(f64::NAN)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn fixture(name: &str) -> Vec<u8> {
        let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../fixtures/bangjae")
            .join(name);
        let b = std::fs::read(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
        if name.ends_with(".gz") {
            use std::io::Read;
            let mut out = vec![];
            flate2::read::GzDecoder::new(&b[..])
                .read_to_end(&mut out)
                .unwrap();
            out
        } else {
            b
        }
    }
    fn at(s: &str) -> NaiveDateTime {
        NaiveDateTime::parse_from_str(s, "%Y%m%d%H%M").unwrap()
    }
    fn row(gubun: &str, code: &str, vals: &[(usize, &str)]) -> Value {
        let mut o = json!({"gubun": gubun, "lnk_id": code, "org_name": "함양", "rtu_name": "평정"});
        for h in 0..24 {
            o[format!("times{h:02}")] = json!("");
        }
        for (h, v) in vals {
            o[format!("times{h:02}")] = json!(v);
        }
        o
    }

    #[test]
    fn 시군_표기를_맞춘다() {
        assert_eq!(sigun_norm("거제"), "거제시");
        assert_eq!(sigun_norm(" 거창군 "), "거창군");
        assert_eq!(sigun_norm("부산"), "부산");
    }

    /// 경남 지점 00시 빈칸은 일누적으로 메운다 — 01시와 이어질 때만
    #[test]
    fn 영시_빈칸_메우기() {
        // 일누적 00시 2.0 · 01시 3.0 → 시간 01시 1.0 과 이어진다 → 00시 = 2.0
        let h = row("시간", "1234", &[(1, "1.0"), (2, "0.0")]);
        let d = row("일", "1234", &[(0, "2.0"), (1, "3.0"), (2, "3.0")]);
        let v = hour_vals(&h, Some(&d));
        assert_eq!(
            (v[0], v[1], v[2], v[3]),
            (Some(2.0), Some(1.0), Some(0.0), None)
        );
        // 일누적 00시가 전날 총량 28.5 를 이월 — 01시 0.0 으로 리셋 → 00시는 비우고, 빈 01시는 일누적01
        let h = row("시간", "1234", &[]);
        let d = row("일", "1234", &[(0, "28.5"), (1, "0.0"), (2, "0.5")]);
        let v = hour_vals(&h, Some(&d));
        assert_eq!((v[0], v[1], v[2]), (None, Some(0.0), Some(0.5)));
        // 01시와 안 이어지면(일누적 차 1.0 ≠ 시간 01시 0.2) 00시를 비운다
        let h = row("시간", "1234", &[(1, "0.2")]);
        let d = row("일", "1234", &[(0, "5.0"), (1, "6.0")]);
        assert_eq!(hour_vals(&h, Some(&d))[0], None);
        // 음수는 0, 일누적 줄이 없으면 시간 줄 그대로
        let h = row("시간", "155", &[(0, "-0.4"), (1, "x")]);
        let v = hour_vals(&h, None);
        assert_eq!((v[0], v[1]), (Some(0.0), None));
    }

    /// 기간 첫날은 시작 시부터 · 끝 날은 끝 시까지, 같은 시군 같은 이름은 번호(기상청이 이름 그대로)
    #[test]
    fn 기간_합과_같은_이름() {
        let mk = |code: &str, name: &str, sg: &str, v: &str| {
            let mut r = row("시간", code, &[(0, v), (5, v), (6, v), (7, v), (23, v)]);
            r["rtu_name"] = json!(name);
            r["org_name"] = json!(sg);
            r
        };
        let d1 = NaiveDate::from_ymd_opt(2026, 12, 13).unwrap();
        let d2 = NaiveDate::from_ymd_opt(2026, 12, 14).unwrap();
        let raw = vec![
            (
                d1,
                vec![
                    mk("8473", "화개", "하동", "1.0"),
                    mk("906", "화개", "하동군", "2.0"),
                ],
            ),
            (
                d2,
                vec![
                    mk("8473", "화개", "하동", "1.0"),
                    mk("906", "화개", "하동군", "2.0"),
                ],
            ),
        ];
        // 13일 06시 ~ 14일 06시: 13일 06 · 07 · 23 + 14일 00 · 05 · 06 = 6칸
        let p = points(&raw, at("202612130600"), at("202612140600"));
        assert_eq!(p.len(), 2);
        assert_eq!(
            (p[0].code.as_str(), p[0].name.as_str(), p[0].sum, p[0].kma),
            ("906", "화개", 12.0, true)
        );
        assert_eq!(
            (p[1].code.as_str(), p[1].name.as_str(), p[1].sum, p[1].kma),
            ("8473", "화개2", 6.0, false)
        );
        assert_eq!(p[1].sigun, "하동군");
        // 같은 이름이면 값이 가까운 쪽
        assert_eq!(find(&p, "하동군", "화개", 6.0).unwrap().code, "8473");
        assert_eq!(find(&p, "하동", "화개", 12.0).unwrap().code, "906");
        assert_eq!(find(&p, "하동군", "화개2", 12.0).unwrap().code, "8473");
        let t = top(&p, 1, 10);
        assert_eq!(t, vec![(12.0, "하동군".to_string(), "화개".to_string())]);
        assert_eq!(top(&p, 2, 1).len(), 1);
    }

    /// 진짜 스방(2026-12-13 00시 ~ 14일 06시, 비 온 날 · 14일 14시에 녹화)을 같은 기간 [강우/강풍] 화면(list3)의 다우지점과 견준다.
    /// 화면 지점 18곳 중 17곳은 그 지점의 우리 값이 화면과 같고, 거제 창호만 우리가 0.5 많다(dt096 시간 · 일누적 줄이 서로 맞는데도).
    /// 시군 1위는 몇 곳 다르다 — 하동은 우리 1위가 기상청 화개(906) 9.0 인데 화면은 경남 화개(8473) 8.5, 남해는 기상청 남해 7.4 인데
    /// 화면은 지족 7.0, 사천은 스방이 '사천' 으로 적은 신등 7.5 가 화면 목록엔 없다 — 화면은 기상청 지점 값을 따로 셈하는 듯.
    /// 규칙은 화면이 아니라 스방 프로그램 `다우지점` 이다. 어긋남이 늘면 이 시험이 알린다
    #[test]
    fn 녹화_화면_다우지점과_견준다() {
        let rd = |f: &str| -> Vec<Value> { serde_json::from_slice(&fixture(f)).unwrap() };
        let raw = vec![
            (
                NaiveDate::from_ymd_opt(2026, 12, 13).unwrap(),
                rd("dt096_20261213.json.gz"),
            ),
            (
                NaiveDate::from_ymd_opt(2026, 12, 14).unwrap(),
                rd("dt096_20261214.json.gz"),
            ),
        ];
        let pts = points(&raw, at("202612130000"), at("202612140600"));
        assert!(pts.len() >= 260, "{}", pts.len());
        assert_eq!(pts.iter().filter(|p| p.kma).count(), 54);
        let screen = rd("list3_20261213_20261214_06.json");
        assert_eq!(screen.len(), 18);
        let mut bad = vec![];
        for s in &screen {
            let sg = s["org_name"].as_str().unwrap();
            let name = s["rtu_name"].as_str().unwrap();
            let v: f64 = s["rtu_rain_val"].as_str().unwrap().parse().unwrap();
            let ours = find(&pts, sg, name, v).map(|p| p.sum);
            if ours != Some(v) {
                bad.push(format!("{sg} {name} 화면 {v} 우리 {ours:?}"));
            }
        }
        assert_eq!(bad, ["거제시 창호 화면 7 우리 Some(7.5)"]);
        assert_eq!(
            find(&pts, "하동군", "화개", 8.5).map(|p| p.code.as_str()),
            Some("8473")
        );
        // 시군마다 1위 — 화면과 이름까지 같은 곳 13(녹화 그대로)
        let per = top(&pts, 1, 18);
        assert_eq!(per.len(), 18);
        let same = screen
            .iter()
            .filter(|s| {
                per.iter().any(|x| {
                    x.1 == s["org_name"].as_str().unwrap()
                        && x.2.trim_end_matches(char::is_numeric) == s["rtu_name"].as_str().unwrap()
                })
            })
            .count();
        assert_eq!(same, 13);
        assert_eq!(
            find(&pts, "산청군", "삼장", 9.5).map(|p| (p.name.as_str(), p.kma)),
            Some(("삼장2", false))
        ); // 같은 이름이 둘 — 값이 맞는 쪽
        let kma = kma_picks(&per, &pts);
        assert!(
            kma.iter().any(|c| c.name == "남해" && c.stn == 295),
            "{kma:?}"
        );
        let t = top(&pts, 2, 10);
        assert_eq!(t.len(), 10);
        assert!(t.windows(2).all(|w| w[0].0 >= w[1].0));
    }

    #[test]
    fn 기상청_지점만_대조한다() {
        let p = |code: &str, name: &str, sum: f64| Point {
            sigun: "하동군".into(),
            name: name.into(),
            orig: name.into(),
            code: code.into(),
            kma: code.len() <= 3,
            sum,
            max: 0.0,
        };
        let pts = vec![p("906", "화개", 8.5), p("8100", "악양", 7.0)];
        let picks = vec![
            (8.5, "하동군".to_string(), "화개".to_string()),
            (7.0, "하동군".to_string(), "악양".to_string()),
            (3.0, "하동군".to_string(), "없는곳".to_string()),
        ];
        let mut c = kma_picks(&picks, &pts);
        assert_eq!(c.len(), 1);
        assert_eq!((c[0].stn, c[0].bang), (906, 8.5));
        assert!(!c[0].differs()); // 기상청 값을 모르면 다르다고 하지 않는다
        c[0].kma = Some(7.6);
        assert!(!c[0].differs());
        c[0].kma = Some(7.5);
        assert!(c[0].differs());
        assert_eq!(diff_text(&c[0]), "하동 화개 8.5mm(기상청 AWS 7.5mm)");
    }
}
