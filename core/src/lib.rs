//! 기상청 자료 → 보고서 칸 값. 파이썬 `kma_data_processor.py`(기상상황보고 · 일일상황보고의 `fill_text_fields`)를 옮기는 자리(2단계).
//!
//! 짜임
//! - [`Fetch`] — 주소 하나를 받아 바이트로. 앱은 진짜로(기상 서버 중계 · 기상청 직접), 시험은 녹화본으로(`tests/golden_kma.rs`)
//! - [`Ctx`] — 기준 일시 · '지금'(멈춘 시계) · 보고서 종류. 파이썬 전역 변수 대신 이것 하나를 넘긴다
//! - 칸 묶음마다 모듈 하나(dates · temps …). 다 옮기면 [`values`] 가 파이썬 `fill_text_fields` 와 같은 {칸: 글자} 를 낸다
//!
//! ⚠️ 주소는 파이썬과 **글자 하나까지 같게** 만든다 — 녹화본을 주소로 찾고, 기상청 캐시 · 중계도 주소로 가른다.
//!    인증키는 `authKey=` 로 비워 두고 받는 쪽(앱 · 녹화)이 채운다.

pub mod alerts;
pub mod dates;
pub mod kma;
pub mod mid;
pub mod natural;
pub mod notice;
pub mod obs;
pub mod parallel;
pub mod rain;
pub mod rtable;
pub mod short;
pub mod source;
pub mod steps;
pub mod temps;
pub mod wait;
pub mod wave;

use std::collections::BTreeMap;

/// 주소 하나 → 바이트. 주소 끝의 `authKey=` 는 받는 쪽이 채운다
pub trait Fetch {
    fn get(&mut self, url: &str) -> Result<Vec<u8>, String>;
    /// 마지막으로 받은 지도 서버 답의 `x-anal`(산사태 그림의 산림청 분석 시각 `YYYYMMDDHH`) — 지도 서버를 거치지 않았으면 None
    fn last_anal(&self) -> Option<String> {
        None
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// 기상상황보고
    Weather,
    /// 일일상황보고
    Daily,
}

impl Kind {
    pub fn name(&self) -> &'static str {
        match self {
            Kind::Weather => "기상상황보고",
            Kind::Daily => "일일상황보고",
        }
    }
    /// 서식에 그 칸 묶음이 없어 기상청을 부르지 않는가 — 파이썬 template_fields.skip(서식 필드 목록에서 정해진 값)
    pub fn skip(&self, group: &str) -> bool {
        match self {
            Kind::Weather => matches!(
                group,
                "현재기온" | "파고" | "시간대별강수" | "다우지점" | "관측최저최고"
            ),
            Kind::Daily => matches!(group, "오전오후최저최고" | "중기예보_장기" | "특보이미지"),
        }
    }
}

pub struct Ctx<'a> {
    /// 보고서 기준 일시 YYYYMMDDHHMM
    pub tm: String,
    /// '지금' — 발표 고르기 등이 쓴다(시험은 녹화 시각으로 멈춘다)
    pub now: chrono::NaiveDateTime,
    pub kind: Kind,
    pub fetch: &'a mut dyn Fetch,
}

/// 칸 값 — 파이썬 fill_text_fields 가 넣는 {칸: 글자}. 아직 옮기지 않은 칸은 빠져 있다
pub type Values = BTreeMap<String, String>;

/// 경남 18개 시군(관제 차례) · 대표 AWS 지점 — emergency/config.DISPLAY_ORDER · REP_STN
pub const SIGUN: [&str; 18] = [
    "창원", "진주", "통영", "사천", "김해", "밀양", "거제", "양산", "의령", "함안", "창녕", "고성",
    "남해", "하동", "산청", "함양", "거창", "합천",
];
pub const REP_STN: [u32; 18] = [
    155, 192, 162, 917, 253, 288, 294, 257, 263, 920, 919, 918, 295, 932, 289, 264, 284, 285,
];

/// 보고서 설정(main_prefs.json) 중 칸 값에 닿는 것 — 파이썬 launcher 가 kdp · wrg 전역에 넣던 것
#[derive(Clone, Debug, Default)]
pub struct Opts {
    /// 기간 강수 시작 'YYYYMMDDHHMM'(`precip_start`) — None 이면 전일 00시부터
    pub precip_start: Option<String>,
    /// `alert_valid_only` · `alert_soon_hours` · `alert_show_places`
    pub alerts: alerts::TextOpts,
    /// 강수량 1강~18강 출처 — None 이면 기상청 AWS(기본). 스방에서 받은 시군 값을 주거나(평균강수량 · '강우/강풍 보고서 기준'),
    /// 일부러 비우게(보고서 기준인데 스방을 못 받음) — 파이썬 `_강수량모으기` → `collect_precipitation(평균값=…)`
    pub rain: Option<rain::Given>,
    /// 일일상황보고 강수량 줄(N일간) — None 이면 옛 한 줄, 빈 목록이면 줄을 뺀다(사용자 2026-12-13). 첫 줄은 precip_start · rain 을 쓴다
    pub rain_rows: Option<Vec<u32>>,
    /// 둘째 줄부터의 출처(rain_rows[1..] 차례) — None 이면 기상청 AWS. 첫 줄이 스방이면 둘째 줄도 스방(사용자 2026-12-14)
    pub rain_more: Vec<Option<rain::Given>>,
}

/// 칸 값 + 보고서를 꾸밀 거리(서버판 server/jobs._기상그림 이 쓰는 전역들)
#[derive(Clone)]
pub struct Full {
    pub v: Values,
    /// 쓴 자료의 기준 — (자료, 언제) 예) ("단기예보", "12.13. 05시 발표"). 고르기 창 왼쪽에 보인다
    pub basis: Vec<(String, String)>,
    /// 날씨 칸 원래 값(+1w1 ~ +10w) — 중기 꼬리 `1` 이 붙기 전(아이콘 고르기용)
    pub weather_raw: BTreeMap<String, String>,
    /// [특보] 칸 줄별 조각
    pub alert_lines: Vec<Vec<alerts::Run>>,
    /// 일자별 통보문 · 그 날 예상 강수량 줄
    pub notice: notice::DayParts,
    /// 날짜 칸 요일 색 번호(5 토 · 6 일 · 공휴일)
    pub weekday: Vec<(String, u32)>,
    /// 현재기온 — 대표지점이 빠져 대신 채운 시군(빨간 글씨)
    pub temp_subs: Vec<temps::Sub>,
    /// 현재기온에 실제로 쓴 정시(YYYYMMDDHHMM) — 기준 정시 자료가 없으면 앞 정시. 하나도 못 받았거나 그 칸이 없는 보고서면 None
    pub temp_tm: Option<String>,
    /// 물었는데 못 받은 칸 — 짝(아침 · 낮) 가운데 한쪽만 비어도 '값이 없는 날' 과 가른다
    pub lost: Vec<String>,
}

/// 'YYYYMMDDHH[MM]' → '12.13. 06시'(분이 있으면 '12.13. 06:30'). 모양이 다르면 그대로
pub fn tm_text(s: &str) -> String {
    let d: String = s.chars().filter(|c| c.is_ascii_digit()).collect();
    if d.len() < 10 {
        return s.to_string();
    }
    let (m, dd, h) = (&d[4..6], &d[6..8], &d[8..10]);
    let m = m.trim_start_matches('0');
    let dd = dd.trim_start_matches('0');
    match d.get(10..12) {
        Some(mi) if mi != "00" => format!("{m}.{dd}. {h}:{mi}"),
        _ => format!("{m}.{dd}. {h}시"),
    }
}

/// 칸 값만(파이썬 fill_text_fields 와 같은 {칸: 글자})
pub fn values(ctx: &mut Ctx, o: &Opts) -> Values {
    full(ctx, o).v
}

/// 칸 값 + 꾸밀 거리
pub fn full(ctx: &mut Ctx, o: &Opts) -> Full {
    let tm = ctx.tm.clone();
    let mut v = Values::new();
    dates::fill(ctx, &mut v);
    steps::step("기온");
    let (temp_subs, temp_tm) = temps::fill(ctx, &mut v);
    steps::step("통보문");
    let notice = notice::fill(ctx, &mut v);
    steps::step("강수량");
    match &o.rain_rows {
        Some(r) if r.is_empty() => {
            for n in 1..=18 {
                v.insert(format!("{n}강"), "none".into());
            }
            v.insert("기준강수량".into(), "기상청 AWS 지점".into());
            rain::layout_marks(&mut v, r);
        }
        r => {
            rain::fill_with(ctx, &mut v, o.precip_start.as_deref(), o.rain.as_ref());
            if let Some(r) = r {
                rain::layout_marks(&mut v, r);
                rain::fill_more(ctx, &mut v, r, &o.rain_more);
            }
        }
    }
    steps::step("단기 · 중기예보");
    let mut md = mid::run(ctx); // 파이썬은 create_weather_summary 안(단기보다 먼저)
    let sh = short::run(ctx);
    short::fill(&sh, &mut v);
    mid::apply_plus4(&mut md, &sh);
    mid::fill(&md, &mut v);
    steps::step("파고 · 관측 기온");
    wave::fill(ctx, &mut v);
    // 관측으로 덮기(파이썬 차례: 오전은 create_weather_summary 안, 오후 · +0cc 는 단기기온 뒤)
    let mut lost: Vec<String> = vec![];
    if !ctx.kind.skip("오전오후최저최고") {
        let morning = obs::min_max_at(ctx, "04");
        let now = ctx.now.format("%Y%m%d%H%M").to_string();
        let day = tm.get(..8).unwrap_or("");
        if morning.is_none() && now >= format!("{day}0430") {
            lost.push("+0오전최저최고".into());
        }
        v.insert(
            "+0오전최저최고".into(),
            morning
                .map(|(lo, hi)| format!("{lo}~{hi}℃"))
                .unwrap_or_else(|| "none".into()),
        );
        if let Some(a) = obs::afternoon_obs(ctx) {
            v.insert("+0오후최저최고".into(), a);
        }
        // 오늘 낮은 단기예보(지난 발표까지)나 관측에 늘 있다 — 지난 날짜를 다시 만드는 것만 빼고
        if now.starts_with(day) && v.get("+0오후최저최고").is_none_or(|x| x == "none") {
            lost.push("+0오후최저최고".into());
        }
    }
    if !ctx.kind.skip("관측최저최고") {
        let c2 = &sh.c[0][2];
        let cc = match obs::min_max_at(ctx, "05") {
            Some((lo, _)) if c2 != "none" => c2
                .parse::<f64>()
                .map(|h| format!("(기온 {lo} ~ {}℃,", obs::round_half_up(h)))
                .unwrap_or_else(|_| "none".into()),
            _ => "none".into(),
        };
        v.insert("+0cc".into(), cc);
    } else {
        v.insert("+0cc".into(), "none".into());
    }
    steps::step("특보");
    let alert_lines = alerts::fill(ctx, &mut v, o.alerts);
    let mut weather_raw = BTreeMap::new();
    for (d, wg) in sh.wg.iter().enumerate() {
        weather_raw.insert(format!("+{}w1", d + 1), wg[0].clone());
        weather_raw.insert(format!("+{}w2", d + 1), wg[1].clone());
    }
    for (k, val) in &md.gw {
        if k.contains('w') {
            weather_raw.insert(k.clone(), val.clone());
        }
    }
    let weekday = dates::weekday_idx(ctx);
    let issued = |s: &str| {
        if s.is_empty() {
            "못 받음".to_string()
        } else {
            format!("{} 발표", tm_text(s))
        }
    };
    // 현재기온 — 그 칸이 있는 보고서만(기상상황보고는 묻지 않는다). 실제로 쓴 정시를 적는다 — 06시 자료가 없어 05시 값을 넣고
    // '06시 관측' 이라고 적지 않게(사용자 2026-12-27). 한 곳도 못 받았으면 시각을 적지 않는다
    let mut basis: Vec<(String, String)> = vec![];
    if !ctx.kind.skip("현재기온") {
        let at = match &temp_tm {
            Some(u) if u.get(..10) != tm.get(..10) => format!(
                "{} 관측({}시 자료 없음)",
                tm_text(u),
                tm.get(8..10).unwrap_or("?")
            ),
            Some(_) => format!("{} 관측", tm_text(&tm)),
            None => "못 받음".to_string(),
        };
        basis.push(("현재기온".into(), at));
    }
    basis.push(("기상개황(통보문)".into(), issued(&notice.issue)));
    // 강수량 줄도 묻는 보고서만. 한 곳도 못 받았으면 기간을 적지 않는다
    if o.rain_rows.as_ref().is_none_or(|r| !r.is_empty()) && !ctx.kind.skip("시간대별강수") {
        let st = o
            .precip_start
            .as_deref()
            .map(tm_text)
            .unwrap_or_else(|| "전일 00시".into());
        basis.push((
            "강수량".into(),
            if (1..=18).all(|n| v.get(&format!("{n}강")).is_none_or(|x| x == "none")) {
                "못 받음".into()
            } else {
                format!("{st} ~ {}", tm_text(&tm))
            },
        ));
    }
    basis.push((
        "단기예보".into(),
        issued(if sh.got { &sh.issue } else { "" }),
    ));
    basis.push(("디지털중기예보".into(), issued(&md.issue))); // 2026-12 부터 매일 18시 한 번
    basis.push(("기상특보".into(), alert_at(ctx, &v, o.alerts.now)));
    Full {
        v,
        basis,
        weather_raw,
        alert_lines,
        notice,
        weekday,
        temp_subs,
        temp_tm,
        lost,
    }
}

/// [자료 기준]의 기상특보 줄 — 실제로 물은 시각([`alerts::fill`] 과 같은 규칙: 일일상황보고는 만드는 때, 기준이 '지금' 뒤면 지금 것).
/// 조회에 실패했으면 '못 받음'
fn alert_at(ctx: &Ctx, v: &Values, at_now: bool) -> String {
    let t = v.get("특보").map_or("none", |s| s.as_str());
    if t == "none" || t.contains("조회 실패") || t.contains("받지 못") {
        return "못 받음".into();
    }
    let now = ctx.now.format("%Y%m%d%H%M").to_string();
    let tm: String = ctx.tm.chars().take(12).collect();
    let at = if at_now || tm >= now { now } else { tm };
    format!("{} 기준", tm_text(&at))
}

/// 파이썬 str(float) 과 같은 글자 — 13.0 → "13.0", 14.7 → "14.7"
pub fn py_float(f: f64) -> String {
    if f.fract() == 0.0 && f.abs() < 1e16 {
        format!("{f:.1}")
    } else {
        format!("{f}")
    }
}

#[cfg(test)]
mod basis_tests {
    use super::*;

    /// 특보 · 매분 관측만 답하는 가짜 받기(`up` 이 거짓이면 모두 실패)
    struct F {
        up: bool,
    }
    impl Fetch for F {
        fn get(&mut self, url: &str) -> Result<Vec<u8>, String> {
            if self.up && url.contains("wrn_now_data") {
                Ok("#START7777\n# 발효 중인 특보 없음\n#7777END\n".into())
            } else if self.up && url.contains("nph-aws2_min") {
                Ok("202612270600 155 0 0 0 0 0 0 3.2 0\n".into())
            } else {
                Err("응답 없음".into())
            }
        }
    }

    /// 06:43 에 만든다 — 보고서 기준 `tm`
    fn at(kind: Kind, tm: &str, up: bool) -> BTreeMap<String, String> {
        let mut f = F { up };
        let mut ctx = Ctx {
            tm: tm.into(),
            now: chrono::NaiveDate::from_ymd_opt(2026, 12, 27)
                .unwrap()
                .and_hms_opt(6, 43, 0)
                .unwrap(),
            kind,
            fetch: &mut f,
        };
        let mut o = Opts::default();
        o.alerts.now = kind == Kind::Daily;
        let b = full(&mut ctx, &o).basis.into_iter().collect();
        temps::take_notes();
        b
    }

    #[test]
    fn 일일_특보는_만든_시각을_적는다() {
        let b = at(Kind::Daily, "202612270600", true);
        assert_eq!(b["기상특보"], "12.27. 06:43 기준");
        assert_eq!(b["현재기온"], "12.27. 06시 관측");
        assert_eq!(b["기상개황(통보문)"], "못 받음");
        assert_eq!(b["강수량"], "못 받음", "기간만 적으면 받은 것처럼 읽힌다");
        // 기상상황보고는 보고 시각의 특보를 묻는다 — 지난 시각이면 그 시각, 아직 안 온 시각이면 지금 것
        let b = at(Kind::Weather, "202612270600", true);
        assert_eq!(b["기상특보"], "12.27. 06시 기준");
        assert!(!b.contains_key("현재기온"), "묻지 않는 자료는 적지 않는다");
        let b = at(Kind::Weather, "202612270700", true);
        assert_eq!(b["기상특보"], "12.27. 06:43 기준");
    }

    #[test]
    fn 하나도_못_받으면_시각을_적지_않는다() {
        let b = at(Kind::Daily, "202612270600", false);
        assert_eq!(b["기상특보"], "못 받음");
        assert_eq!(b["현재기온"], "못 받음");
    }
}

#[cfg(test)]
mod tm_text_tests {
    #[test]
    fn 기준_시각_글() {
        assert_eq!(super::tm_text("202612130600"), "12.13. 06시");
        assert_eq!(super::tm_text("2026121305"), "12.13. 05시");
        assert_eq!(super::tm_text("202612121730"), "12.12. 17:30");
        assert_eq!(super::tm_text("2026-12-12 00"), "12.12. 00시");
        assert_eq!(super::tm_text("?"), "?");
    }
}
