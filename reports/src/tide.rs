//! 조위 — 상황판단회의 '대조기 고조정보' 표(국립해양조사원 실시간 고조정보 꼴).
//!
//! - 자료: 공공데이터포털 `GetSurveyTideLevelApiService`(해양조사원 조위관측소 실측 · 예측, 키 `{DATA_GO_KR_KEY}` 는 앱이 채운다).
//!   `min=10` 하루 144개가 가장 촘촘하다(`min=1` 은 INVALID_REQUEST_PARAMETER_ERROR). 예측(`tdlvHgt`)으로 센다.
//! - 지점 · 4단계 기준(관심 · 주의 · 경계 · 위험, cm)은 경남기상지도 `app/tide.py` 와 같다(khoa.go.kr/hightide, 2026-11-01).
//! - 최고조위 = 기준 시각부터 24시간 안 예측의 가장 높은 만조. 봉우리는 앞뒤 세 점 포물선으로, 관심 · 주의 시작 · 종료는
//!   10분 사이 직선으로 메워 분 단위(2026-07-18 회의 원본: 마산 22:04 · 22:59 · 00:01(191) · 00:58 · 01:40 과 몇 분 안).
//! - 대조기: API 가 주지 않는다 — 달 나이(삭 · 망 뒤 −1~+3일)로 셈한다(공식 공지와 하루 어긋날 수 있다).
use crate::table::Grid;
use chrono::{Datelike, Duration, NaiveDate, NaiveDateTime, Timelike};
use jaenan_core::Ctx;

const URL: &str = "https://apis.data.go.kr/1192136/surveyTideLevel/GetSurveyTideLevelApiService?serviceKey={DATA_GO_KR_KEY}&type=json";
const WD: [&str; 7] = ["월", "화", "수", "목", "금", "토", "일"];

pub struct Station {
    pub code: &'static str,
    pub name: &'static str,
    /// 관심 · 주의 · 경계 · 위험(cm)
    pub cuts: [f64; 4],
}
pub const STATIONS: [Station; 4] = [
    Station {
        code: "DT_0062",
        name: "마산",
        cuts: [162.0, 182.0, 228.0, 280.0],
    },
    Station {
        code: "DT_0029",
        name: "거제도",
        cuts: [221.0, 241.0, 265.0, 290.0],
    },
    Station {
        code: "DT_0014",
        name: "통영",
        cuts: [280.0, 300.0, 322.0, 345.0],
    },
    Station {
        code: "DT_0016",
        name: "여수",
        cuts: [362.0, 382.0, 411.0, 440.0],
    },
];

/// 지점 하나의 다음 24시간 최고조위
#[derive(Clone, Debug)]
pub struct Peak {
    pub name: String,
    pub t: NaiveDateTime,
    pub h: f64,
    pub cuts: [f64; 4],
    /// (관심 시작, 주의 시작, 주의 종료, 관심 종료)
    pub cross: [Option<NaiveDateTime>; 4],
}
impl Peak {
    /// 0 안전 · 1 관심 · 2 주의 · 3 경계 · 4 위험
    pub fn stage(&self) -> usize {
        self.cuts.iter().filter(|&&c| self.h >= c).count()
    }
}

/// 하루 예측 [(시각, cm)]
fn day(ctx: &mut Ctx, code: &str, d: NaiveDate) -> Result<Vec<(NaiveDateTime, f64)>, String> {
    let url = format!(
        "{URL}&obsCode={code}&reqDate={}&min=10&numOfRows=144&pageNo=1",
        d.format("%Y%m%d")
    );
    let b = ctx.fetch.get(&url)?;
    let j: serde_json::Value =
        serde_json::from_slice(&b).map_err(|_| "조위 응답이 JSON 이 아님".to_string())?;
    let rc = j["header"]["resultCode"].as_str().unwrap_or("");
    if rc != "00" && rc != "0" {
        return Err(format!(
            "조위 API {rc}: {}",
            j["header"]["resultMsg"].as_str().unwrap_or("")
        ));
    }
    Ok(j["body"]["items"]["item"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|x| {
                    Some((
                        NaiveDateTime::parse_from_str(x["obsrvnDt"].as_str()?, "%Y-%m-%d %H:%M")
                            .ok()?,
                        x["tdlvHgt"].as_f64()?,
                    ))
                })
                .collect()
        })
        .unwrap_or_default())
}

fn lerp_t(a: (NaiveDateTime, f64), b: (NaiveDateTime, f64), c: f64) -> NaiveDateTime {
    let f = if (b.1 - a.1).abs() < 1e-9 {
        0.0
    } else {
        ((c - a.1) / (b.1 - a.1)).clamp(0.0, 1.0)
    };
    a.0 + Duration::seconds(((b.0 - a.0).num_seconds() as f64 * f).round() as i64)
}

/// 예측 곡선 → 기준부터 24시간 안 가장 높은 만조 · 관심/주의 넘나드는 시각
pub fn peak_of(st: &Station, pts: &[(NaiveDateTime, f64)], from: NaiveDateTime) -> Option<Peak> {
    let to = from + Duration::hours(24);
    let i = (1..pts.len().saturating_sub(1))
        .filter(|&i| {
            pts[i].0 >= from
                && pts[i].0 <= to
                && pts[i - 1].1 <= pts[i].1
                && pts[i].1 > pts[i + 1].1
        })
        .max_by(|&a, &b| pts[a].1.partial_cmp(&pts[b].1).unwrap())?;
    // 포물선 꼭짓점(10분 간격)
    let (y0, y1, y2) = (pts[i - 1].1, pts[i].1, pts[i + 1].1);
    let den = y0 - 2.0 * y1 + y2;
    let dx = if den.abs() < 1e-9 {
        0.0
    } else {
        (0.5 * (y0 - y2) / den).clamp(-1.0, 1.0)
    };
    let h = y1 - 0.25 * (y0 - y2) * dx;
    let step = (pts[i + 1].0 - pts[i].0).num_seconds() as f64;
    let t = pts[i].0 + Duration::seconds((dx * step).round() as i64);
    let mut cross = [None; 4];
    for (k, c) in [st.cuts[0], st.cuts[1]].into_iter().enumerate() {
        if h < c {
            continue;
        }
        // 앞으로 — 봉우리에서 거슬러 처음 기준 아래로
        let mut j = i;
        while j > 0 && pts[j - 1].1 >= c {
            j -= 1;
        }
        if j > 0 {
            cross[k] = Some(lerp_t(pts[j - 1], pts[j], c));
        }
        let mut j = i;
        while j + 1 < pts.len() && pts[j + 1].1 >= c {
            j += 1;
        }
        if j + 1 < pts.len() {
            cross[3 - k] = Some(lerp_t(pts[j], pts[j + 1], c));
        }
    }
    Some(Peak {
        name: st.name.into(),
        t,
        h: h.round(),
        cuts: st.cuts,
        cross,
    })
}

/// 네 지점 — 못 받은 지점은 빠진다. (봉우리들, 실패 까닭들)
pub fn peaks(ctx: &mut Ctx, from: NaiveDateTime) -> (Vec<Peak>, Vec<String>) {
    let (mut out, mut errs) = (vec![], vec![]);
    for st in &STATIONS {
        let mut pts = vec![];
        let mut bad = None;
        for n in 0..=1 {
            match day(ctx, st.code, from.date() + Duration::days(n)) {
                Ok(v) => pts.extend(v),
                Err(e) => bad = Some(e),
            }
        }
        pts.sort_by_key(|p| p.0);
        match peak_of(st, &pts, from) {
            Some(p) => out.push(p),
            None => errs.push(format!(
                "{}: {}",
                st.name,
                bad.unwrap_or_else(|| "예측 없음".into())
            )),
        }
    }
    (out, errs)
}

/// 달 나이(일, 0 = 삭) — 2000-01-06 18:14 UTC 삭 기준, 삭망월 29.530588853일
pub fn moon_age(t: NaiveDateTime) -> f64 {
    let base = NaiveDate::from_ymd_opt(2000, 1, 7)
        .unwrap()
        .and_hms_opt(3, 14, 0)
        .unwrap(); // KST
    let d = (t - base).num_seconds() as f64 / 86400.0;
    d.rem_euclid(29.530588853)
}

/// 대조기(계산) — 삭 · 망 뒤 −1~+3일 구간. 기준 시각이 그 안이면 Some((시작일, 끝일))
pub fn spring_now(t: NaiveDateTime) -> Option<(NaiveDate, NaiveDate)> {
    let age = moon_age(t);
    for syz in [0.0, 14.765294, 29.530588853] {
        let off = age - syz;
        if (-1.0..=3.0).contains(&off) {
            let s = t - Duration::seconds((off * 86400.0) as i64);
            return Some((
                (s - Duration::days(1)).date(),
                (s + Duration::days(3)).date(),
            ));
        }
    }
    None
}

fn md_wd(t: NaiveDateTime) -> String {
    let t = t + Duration::seconds(30); // hm 과 같은 반올림 — 23:59:40 은 다음 날
    format!(
        "{}.{}({})",
        t.month(),
        t.day(),
        WD[t.weekday().num_days_from_monday() as usize]
    )
}
/// 'HH:MM' — 가장 가까운 분으로
fn hm(t: Option<NaiveDateTime>) -> String {
    t.map(|t| t + Duration::seconds(30))
        .map(|t| format!("{:02}:{:02}", t.hour(), t.minute()))
        .unwrap_or_else(|| "-".into())
}

/// '대조기 고조정보 : 대조기 해당없음' · '대조기 고조정보 : 대조기(7.19.~7.23., 계산)'
pub fn title(t: NaiveDateTime) -> String {
    match spring_now(t) {
        Some((a, b)) => format!(
            "대조기 고조정보 : 대조기({}.{}.~{}.{}., 달 나이로 계산)",
            a.month(),
            a.day(),
            b.month(),
            b.day()
        ),
        None => "대조기 고조정보 : 대조기 해당없음".into(),
    }
}

/// 표 — 원본(2026-07-18 회의)과 같은 두 줄 머리 12칸
pub fn grid(peaks: &[Peak]) -> Grid {
    let mut g = vec![
        vec![
            "지역",
            "최고조위",
            "",
            "고조정보(4단계) 발생 예상 시간",
            "",
            "",
            "",
            "",
            "4단계 고조정보 기준",
            "",
            "",
            "",
        ]
        .into_iter()
        .map(String::from)
        .collect::<Vec<_>>(),
        vec![
            "",
            "일시",
            "높이",
            "관심\n시작",
            "주의\n시작",
            "최고조위",
            "주의\n종료",
            "관심\n종료",
            "관심",
            "주의",
            "경계",
            "위험",
        ]
        .into_iter()
        .map(String::from)
        .collect(),
    ];
    let mut fills = vec![];
    for p in peaks {
        let st = p.stage();
        g.push(vec![
            p.name.clone(),
            format!("{}\n{}", md_wd(p.t), hm(Some(p.t))),
            format!("{}", p.h),
            hm(p.cross[0]),
            hm(p.cross[1]),
            format!("{}\n({}cm)", hm(Some(p.t)), p.h),
            hm(p.cross[2]),
            hm(p.cross[3]),
            format!("{}", p.cuts[0]),
            format!("{}", p.cuts[1]),
            format!("{}", p.cuts[2]),
            format!("{}", p.cuts[3]),
        ]);
        let stage_rgb: [Option<[u8; 3]>; 5] = [
            None,
            Some([222, 235, 247]),
            Some([255, 242, 204]),
            Some([252, 213, 180]),
            Some([255, 199, 206]),
        ];
        let mut f = vec![None; 12];
        f[2] = stage_rgb[st];
        f[5] = stage_rgb[st];
        fills.push(f);
    }
    Grid {
        grid: g,
        widths: vec![9.0, 11.0, 7.0, 8.0, 8.0, 11.0, 8.0, 8.0, 7.5, 7.5, 7.5, 7.5],
        header_rows: 2,
        fills,
        sups: vec![],
        merges: vec![(0, 8, 0, 11), (0, 3, 0, 7), (0, 1, 0, 2), (0, 0, 1, 0)],
        fill_mm: None,
        pt: Some(9.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn t(s: &str) -> NaiveDateTime {
        NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M").unwrap()
    }
    #[test]
    fn peak_and_cross() {
        // 마산 2026-07-18~19 예측(10분, 공공데이터포털 실제 응답) — 원본 회의 자료: 22:04 · 22:59 · 00:01(191) · 00:58 · 01:40
        let raw = [
            ("2026-07-18 21:40", 150.5),
            ("2026-07-18 21:50", 155.3),
            ("2026-07-18 22:00", 159.8),
            ("2026-07-18 22:10", 164.1),
            ("2026-07-18 22:20", 168.2),
            ("2026-07-18 22:30", 172.1),
            ("2026-07-18 22:40", 175.7),
            ("2026-07-18 22:50", 179.0),
            ("2026-07-18 23:00", 182.0),
            ("2026-07-18 23:10", 184.6),
            ("2026-07-18 23:20", 186.9),
            ("2026-07-18 23:30", 188.7),
            ("2026-07-18 23:40", 190.1),
            ("2026-07-18 23:50", 191.0),
            ("2026-07-19 00:00", 191.4),
            ("2026-07-19 00:10", 191.2),
            ("2026-07-19 00:20", 190.4),
            ("2026-07-19 00:30", 189.0),
            ("2026-07-19 00:40", 187.0),
            ("2026-07-19 00:50", 184.3),
            ("2026-07-19 01:00", 181.0),
            ("2026-07-19 01:10", 177.0),
            ("2026-07-19 01:20", 172.4),
            ("2026-07-19 01:30", 167.3),
            ("2026-07-19 01:40", 161.6),
            ("2026-07-19 01:50", 155.5),
        ];
        let pts: Vec<(NaiveDateTime, f64)> = raw.iter().map(|(a, b)| (t(a), *b)).collect();
        let p = peak_of(&STATIONS[0], &pts, t("2026-07-18 20:00")).unwrap();
        assert_eq!(p.h, 191.0);
        assert_eq!(hm(Some(p.t)), "00:02"); // 00:01:40
        assert_eq!(hm(p.cross[0]), "22:05");
        assert_eq!(hm(p.cross[1]), "23:00");
        assert_eq!(hm(p.cross[2]), "00:57");
        assert_eq!(hm(p.cross[3]), "01:39");
        assert_eq!(p.stage(), 2);
        let g = grid(&[p]);
        assert_eq!(g.grid[2][5], "00:02\n(191cm)");
    }
    #[test]
    fn spring_calc() {
        // 2026-07-14 삭(KST 18:43) → 7.13~7.17 언저리, 7.18 은 아님 — 원본 '대조기 해당없음'
        assert!(spring_now(t("2026-07-18 20:00")).is_none());
        assert!(spring_now(t("2026-07-15 12:00")).is_some());
    }
}
