//! 일일상황보고 1쪽 — AI 고르기 · 내용 칸 다듬기(사용자 2026-12-12 "api로 문구수정하고 우선순위 정하는것도 하자").
//!
//! 도 보고서 · 소방 문서 28일치를 견주어 만든 설계(work/corpus/analysis — rules.md · style.md · prompt_fire.md)를 따른다.
//! - AI 는 **고르기 · 내용 칸 글 · 까닭 · 알림**만 낸다. 날짜 · 시각 · 곳 · 완진 · 인명 · 재산은 코드가 소방 원문 값으로 채운다
//!   — 숫자가 AI 를 거치지 않는다.
//! - 코드가 점수([`fire::score`])를 붙여 주고, 뺄 것([`fire::never_auto`])은 미리 뺀다. 금칙어는 나온 글에서 다시 본다.
//! - 검사에 떨어진 줄은 규칙 글(`Item::row()`)로, 전체가 떨어지면 점수 고르기로 — AI 없이도 보고서는 나온다.
//! - 열쇠는 위키 AI 와 같은 `ANTHROPIC_API_KEY`. 모델 `DAILY_AI_MODEL`(기본 claude-opus-5-5). 끄기 `DAILY_AI=0`.
use jaenan_reports::fire::{self, Item, Row};
use serde_json::{Value, json};

use crate::App;

const PROMPT: &str = include_str!("prompts/daily_fire.md");
const FLAGS: [&str; 6] = [
    "내용_빈칸",
    "인명_확인",
    "재산_조사중",
    "진화중",
    "실명_가림",
    "원문_오타의심",
];
const BANNED: [&str; 11] = [
    "자살",
    "자해",
    "번개탄",
    "투신",
    "목맴",
    "음독",
    "시건",
    "신변확인",
    "임산부",
    "임부",
    "심폐",
];

/// AI 가 고른 줄 하나(보고서에 넣을 글까지)
#[derive(Debug, Clone, PartialEq)]
pub struct Pick {
    /// 소방 항목 열쇠(`Item::id`)
    pub key: String,
    /// 내용 칸 줄들(공개본)
    pub body: Vec<String>,
    pub reason: String,
    pub flags: Vec<String>,
    /// 검사에 떨어져 규칙 글로 바꿨으면 그 까닭
    pub fixed: Option<String>,
}

pub fn on() -> bool {
    !std::env::var("DAILY_AI").is_ok_and(|v| v.trim() == "0")
}

tokio::task_local! {
    /// 이번 요청이 고른 모델(PC 설정 › AI 모델 — sonnet · opus, 사용자 2026-12-16). 없으면 DAILY_AI_MODEL · 기본
    pub static PICKED: String;
}

/// PC 가 보낸 고르기 → 모델 이름(정해진 둘만)
pub fn model_of(v: &str) -> String {
    match v {
        "opus" => "claude-opus-5-5".into(),
        "sonnet" => "claude-sonnet-5-5".into(),
        _ => String::new(),
    }
}

fn model() -> String {
    if let Ok(m) = PICKED.try_with(|m| m.clone())
        && !m.is_empty()
    {
        return m;
    }
    std::env::var("DAILY_AI_MODEL")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "claude-opus-5-5".into())
}

pub fn schema() -> Value {
    json!({
        "type": "object", "additionalProperties": false,
        "required": ["rows", "rejected", "none"],
        "properties": {
            "rows": {"type": "array", "items": {
                "type": "object", "additionalProperties": false,
                "required": ["id", "kind", "body_public", "body_internal", "reason", "flags"],
                "properties": {
                    "id": {"type": "integer"},
                    "kind": {"type": "string"},
                    "body_public": {"type": "array", "items": {"type": "string"}},
                    "body_internal": {"type": "array", "items": {"type": "string"}},
                    "reason": {"type": "string"},
                    "flags": {"type": "array", "items": {"type": "string", "enum": FLAGS}}
                }
            }},
            "rejected": {"type": "array", "items": {
                "type": "object", "additionalProperties": false,
                "required": ["id", "reason"],
                "properties": {"id": {"type": "integer"}, "reason": {"type": "string"}}
            }},
            "none": {"type": "boolean"}
        }
    })
}

/// AI 에 줄 항목들(뺄 것 뺀 뒤) — (보내는 차례 번호 → 항목)
pub fn candidates(items: &[Item]) -> Vec<&Item> {
    items.iter().filter(|i| !fire::never_auto(i)).collect()
}

/// 사용자 메시지(그날 입력 JSON)
pub fn input(day: chrono::NaiveDate, cands: &[&Item], manual: usize) -> String {
    let items: Vec<Value> = cands
        .iter()
        .enumerate()
        .map(|(n, i)| {
            json!({
                "id": n, "sec": i.sec, "label": i.label,
                "date": i.date.map(|d| d.to_string()), "time": i.time, "out": i.out,
                "place": i.place, "what": i.what, "cause": i.cause, "detail": i.detail,
                "people": i.people, "who": i.who, "money": i.money,
                "score": (fire::score(i) * 10.0).round() / 10.0, "raw": i.raw,
            })
        })
        .collect();
    json!({
        "report_date": day.to_string(),
        "window": format!("{} 06:00 ~ {} 06:00", day.pred_opt().unwrap_or(day), day),
        "target_rows": 4, "manual_rows": manual, "items": items,
    })
    .to_string()
}

/// 숫자 토막(쉼표 · 끝 점 뗌) — '\d[\d,.]*'
fn nums(s: &str) -> Vec<String> {
    let mut out = vec![];
    let mut cur = String::new();
    for c in s.chars() {
        if c.is_ascii_digit() || (!cur.is_empty() && (c == ',' || c == '.')) {
            cur.push(c);
        } else if !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out.into_iter()
        .map(|n| n.replace(',', "").trim_end_matches('.').to_string())
        .collect()
}

/// 공개본이 내부용에서 이름만 ○ 로 가린 것인가 — ○ 묶음은 한 글자 이상 아무 글자나
fn masked_of(public: &str, internal: &str) -> bool {
    if public == internal {
        return true;
    }
    // ○ 로 나눈 토막들이 차례대로, 처음 · 끝은 붙어서 나와야 한다
    let parts: Vec<&str> = public.split(['○', '◯']).collect();
    let (first, last) = (parts[0], parts[parts.len() - 1]);
    let Some(mut rest) = internal.strip_prefix(first) else {
        return false;
    };
    for mid in &parts[1..parts.len() - 1] {
        if mid.is_empty() {
            continue;
        }
        // 가린 자리는 적어도 한 글자
        let skip1 = rest.chars().next().map(char::len_utf8).unwrap_or(0);
        if skip1 == 0 {
            return false;
        }
        match rest[skip1..].find(mid) {
            Some(k) => rest = &rest[skip1 + k + mid.len()..],
            None => return false,
        }
    }
    rest.chars().count() > last.chars().count() && rest.ends_with(last)
}

/// 한 줄 검사 — 통과하면 None, 아니면 까닭
fn check_row(it: &Item, public: &[String], internal: &[String]) -> Option<String> {
    let all = format!("{}\n{}", public.join("\n"), internal.join("\n"));
    if let Some(b) = BANNED.iter().find(|b| all.contains(*b)) {
        return Some(format!("금칙어 '{b}'"));
    }
    let fire_ = it.sec == "화재";
    let max = if fire_ { 2 } else { 1 };
    if public.is_empty() || public.len() > max || internal.len() != public.len() {
        return Some("줄 수가 맞지 않음".into());
    }
    // 화재 첫 줄은 대상 + 피해를 합친 글이라 길다(사용자 2026-12-15)
    if public
        .iter()
        .any(|l| l.chars().count() > if fire_ { 80 } else { 60 })
    {
        return Some("한 줄이 너무 김".into());
    }
    let src: String = [
        it.raw.join(" "),
        it.what.clone(),
        it.cause.clone(),
        it.detail.clone(),
    ]
    .join(" ")
    .replace(',', "");
    if let Some(n) = nums(&internal.join(" "))
        .into_iter()
        .find(|n| !src.contains(n.as_str()))
    {
        return Some(format!("원문에 없는 숫자 '{n}'"));
    }
    // 이름을 ○ 로 가리지 않는다(사용자 2026-12-14 "익명화 마스킹 하지마 전부") — 원문보다 ○ 가 많으면 원문 글로
    let rings = |s: &str| s.chars().filter(|c| matches!(c, '○' | '◯')).count();
    if rings(&internal.join(" ")) > rings(&src) {
        return Some("이름을 ○ 로 가림 — 원문 글로".into());
    }
    if public.iter().zip(internal).any(|(p, i)| !masked_of(p, i)) {
        return Some("공개본이 내부용과 다름(이름 가림 말고)".into());
    }
    None
}

fn clean(s: &str) -> String {
    s.chars()
        .filter(|c| !matches!(c, '「' | '」' | '『' | '』' | '*' | '※'))
        .collect::<String>()
        .trim()
        .to_string()
}

fn strs(v: &Value) -> Vec<String> {
    v.as_array()
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str().map(clean))
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

/// AI 답(JSON) → 고른 줄들. 틀린 답이면 Err(규칙 고르기로 떨어지게)
pub fn parse_answer(text: &str, cands: &[&Item], manual: usize) -> Result<Vec<Pick>, String> {
    let t = text.trim();
    let t = t
        .strip_prefix("```json")
        .or_else(|| t.strip_prefix("```"))
        .map(|x| x.trim_end_matches("```"))
        .unwrap_or(t);
    let v: Value =
        serde_json::from_str(t.trim()).map_err(|_| "AI 답이 JSON 이 아님".to_string())?;
    let rows = v["rows"].as_array().ok_or("AI 답에 rows 가 없음")?;
    let want = 4usize.saturating_sub(manual).max(1).min(cands.len());
    let mut seen = std::collections::HashSet::new();
    let mut out = vec![];
    for r in rows {
        let Some(id) = r["id"].as_u64().map(|x| x as usize) else {
            return Err("AI 답 id 가 숫자가 아님".into());
        };
        let Some(it) = cands.get(id) else {
            return Err(format!("AI 가 없는 항목 {id} 을 골랐음"));
        };
        if !seen.insert(id) {
            return Err(format!("AI 가 항목 {id} 을 두 번 골랐음"));
        }
        if fire::never_auto(it) {
            continue; // 두 겹 — 뺄 것이 섞여 오면 버린다
        }
        let public = strs(&r["body_public"]);
        let internal = strs(&r["body_internal"]);
        let mut flags: Vec<String> = strs(&r["flags"])
            .into_iter()
            .filter(|f| {
                FLAGS.contains(&f.as_str())
                    && !["내용_빈칸", "진화중", "재산_조사중", "실명_가림"].contains(&f.as_str())
            })
            .collect();
        // 사실과 이어진 알림은 코드가 다시 센다
        if it.what.trim().is_empty() {
            flags.push("내용_빈칸".into());
        }
        if it.sec == "화재" && it.out.is_none() {
            flags.push("진화중".into());
        }
        if it.sec == "화재" && (it.money.contains("조사") || it.money.trim().is_empty()) {
            flags.push("재산_조사중".into());
        }
        let mut reason: String = clean(r["reason"].as_str().unwrap_or(""))
            .chars()
            .take(80)
            .collect();
        let src = it.raw.join(" ").replace(',', "");
        if nums(&reason).iter().any(|n| !src.contains(n.as_str())) {
            reason.clear();
        }
        // 이름은 가리지 않는다 — 원문 이름 그대로(사용자 2026-12-13 "익명화는 하지마"). 공개본은 검사에만 쓴다
        let (body, fixed) = match check_row(it, &public, &internal) {
            None => (internal, None),
            Some(why) => (vec![], Some(why)),
        };
        out.push(Pick {
            key: it.id.clone(),
            body,
            reason,
            flags,
            fixed,
        });
    }
    if out.is_empty() && !cands.is_empty() {
        return Err("AI 가 한 줄도 고르지 않음".into());
    }
    // 줄 수 — 넘치면(다섯째 줄 하나는 봐줌) 뒤에서 자르고, 모자라면 점수 차례로 채운다
    out.truncate(want + 1);
    if out.len() < want {
        let have: Vec<String> = out.iter().map(|p| p.key.clone()).collect();
        let owned: Vec<Item> = cands.iter().map(|i| (*i).clone()).collect();
        for it in fire::score_pick(&owned, manual) {
            if out.len() >= want {
                break;
            }
            if !have.contains(&it.id) {
                out.push(Pick {
                    key: it.id.clone(),
                    body: vec![],
                    reason: "AI 가 덜 골라 점수로 채움".into(),
                    flags: vec![],
                    fixed: None,
                });
            }
        }
    }
    Ok(out)
}

/// 고른 줄 → 표 줄(글은 AI 것, 나머지 칸은 원문 값). 고른 키가 문서에 없으면 건너뛴다
pub fn rows(items: &[Item], picks: &[Pick]) -> Vec<Row> {
    let v: Vec<(String, Vec<String>)> = picks
        .iter()
        .map(|p| (p.key.clone(), p.body.clone()))
        .collect();
    fire::rows_with(items, &v)
}

/// 파일 하나 → AI 고르기 답(고르기 창 · PC 앱 중계 같은 꼴): {picks: [{key, body, reason, flags, fixed}], usage}
pub async fn pick_file(app: &App, path: &std::path::Path) -> Result<Value, String> {
    let p = path.to_path_buf();
    let m = tokio::task::spawn_blocking(move || fire::read(&p))
        .await
        .map_err(|e| e.to_string())??;
    let day = m.end.unwrap_or_else(|| chrono::Local::now().date_naive());
    let (picks, usage) = pick(app, day, &m.items, 0).await?;
    tracing::info!("[일일상황보고] AI 고르기 {}줄 · {usage}", picks.len());
    Ok(json!({
        "picks": picks.iter().map(|p| json!({"key": p.key, "body": p.body, "reason": p.reason, "flags": p.flags, "fixed": p.fixed})).collect::<Vec<_>>(),
        "usage": usage,
    }))
}

/// 한 번 — 소방 항목 → AI 고르기 · 다듬기. (고른 줄, 쓴 토큰)
pub async fn pick(
    app: &App,
    day: chrono::NaiveDate,
    items: &[Item],
    manual: usize,
) -> Result<(Vec<Pick>, Value), String> {
    if crate::wiki_ai::api_key(app).is_empty() {
        return Err("서버에 AI 열쇠(ANTHROPIC_API_KEY)가 없음".into());
    }
    let cands = candidates(items);
    if cands.is_empty() {
        return Ok((vec![], json!({})));
    }
    let system = json!([{"type": "text", "text": PROMPT, "cache_control": {"type": "ephemeral"}}]);
    let (text, usage) = crate::wiki_ai::call_with(
        app,
        system,
        &input(day, &cands, manual),
        json!({"effort": "medium", "format": {"type": "json_schema", "schema": schema()}}),
        &model(),
        16000,
    )
    .await?;
    let picks = parse_answer(&text, &cands, manual)?;
    Ok((picks, usage))
}

/// 2쪽(행안부) 다듬기 지시 — 줄 수 · 차례 · 숫자는 그대로, 오타 · 겹친 말 · 끝맺음만 가볍게(사용자 2026-12-13 "행안부꺼도 ai로 다듬어줘" → "잘 정리된 문서니 크게 만지지 마")
const PROMPT_MOIS: &str = "당신은 경상남도 재난안전상황실의 「도민 재난안전 일일상황」 2쪽(재난안전 예방활동 등)을 다듬는 사람입니다.\n\
입력은 행정안전부 「국민 안전관리 일일상황(06시)」에서 읽은 묶음(대처상황)과 주요 사고 항목입니다. 각 묶음의 줄들을 도 보고서 문체로 다듬어 돌려주세요.\n\
규칙:\n\
- 줄 수와 차례를 바꾸지 않는다. 입력 줄 하나 → 출력 줄 하나. 합치거나 나누거나 빼지 않는다.\n\
- 숫자 · 날짜 · 시각 · 지명 · 기관명 · 건수 · 단위는 한 글자도 바꾸지 않는다. 새 숫자를 만들지 않는다.\n\
- 줄 앞 머리표(○ ※ * -)와 줄 앞 괄호 이름(예: (발생현황), (조치사항), (인명피해))은 그대로 둔다.\n\
- 원문은 대부분 이미 잘 정리된 공문이다. **거의 그대로 둔다** — 대부분의 줄은 입력과 똑같이 돌려준다(사용자 2026-12-13 \"크게 만지지 마\").\n\
- 고치는 것은 이것뿐: 뚜렷한 오타 · 띄어쓰기, 같은 말이 두 번 겹친 곳, 끝맺음이 문장형('~하였음/~하고 있음')인 곳 → '~함/~중'.\n\
- 낱말을 바꿔 쓰거나 줄이거나 문장을 다시 짜지 않는다. 사실 · 꾸밈말도 빼지 않는다. 개인 이름 · 전화번호는 넣지 않는다.\n\
- 앞 칸(들여쓰기)은 쓰지 않는다 — 코드가 원문 그대로 붙인다.\n\
\n\
상자 고르기(입력 `panels` — 행안부 문서의 '< 제목 >' 상자들, id · 어느 묶음 아래인지 · 제목 · 글):\n\
- 도 보고서 2쪽에 넣을 상자의 id 만 `panels` 로 돌려준다. 글은 고치지 않는다.\n\
- 넣는다: 한랭질환 · 온열질환 현황, 경상남도(경남) · 도내 시군이 나오는 회의 · 조치 · 점검.\n\
- 뺀다: 전력수급 전망처럼 경남과 상관없는 전국 일반 표, 다른 시도만의 회의 · 조치.\n\
- 애매하면 뺀다.";

fn schema_mois() -> Value {
    json!({
        "type": "object", "additionalProperties": false,
        "required": ["items", "panels"],
        "properties": {"panels": {"type": "array", "items": {"type": "integer"}},
            "items": {"type": "array", "items": {
            "type": "object", "additionalProperties": false,
            "required": ["id", "lines"],
            "properties": {
                "id": {"type": "integer"},
                "lines": {"type": "array", "items": {"type": "string"}}
            }
        }}}
    })
}

/// 행안부 파일 하나 → 2쪽 다듬은 글 `{blocks: [{key, lines}], accidents: [{key, lines}], changed, usage}` — 검사([`jaenan_reports::mois::polish`])는 넣을 때
pub async fn polish_mois_file(app: &App, path: &std::path::Path) -> Result<Value, String> {
    use jaenan_reports::mois;
    if crate::wiki_ai::api_key(app).is_empty() {
        return Err("서버에 AI 열쇠(ANTHROPIC_API_KEY)가 없음".into());
    }
    let p = path.to_path_buf();
    let m = tokio::task::spawn_blocking(move || mois::read(&p))
        .await
        .map_err(|e| e.to_string())??;
    let all: Vec<(&str, &mois::Block)> = m
        .blocks
        .iter()
        .map(|b| ("대처상황", b))
        .chain(m.accidents.iter().map(|b| ("주요사고", b)))
        .collect();
    if all.is_empty() && m.panels.is_empty() {
        return Ok(json!({"blocks": [], "accidents": [], "changed": 0, "usage": {}}));
    }
    let panels: Vec<Value> = m
        .panels
        .iter()
        .enumerate()
        .map(|(n, x)| json!({"id": n, "block": x.block, "caption": x.caption, "lines": x.lines}))
        .collect();
    let items: Vec<Value> = all
        .iter()
        .enumerate()
        .map(|(n, (k, b))| json!({"id": n, "kind": k, "title": b.title, "lines": b.lines.iter().map(|l| l.trim()).collect::<Vec<_>>()}))
        .collect();
    let system =
        json!([{"type": "text", "text": PROMPT_MOIS, "cache_control": {"type": "ephemeral"}}]);
    let (text, usage) = crate::wiki_ai::call_with(
        app,
        system,
        &json!({"items": items, "panels": panels}).to_string(),
        json!({"effort": "low", "format": {"type": "json_schema", "schema": schema_mois()}}),
        &model(),
        16000,
    )
    .await?;
    let v: Value =
        serde_json::from_str(text.trim()).map_err(|e| format!("AI 답을 못 읽음 — {e}"))?;
    let (mut bs, mut ac) = (vec![], vec![]);
    for x in v["items"].as_array().into_iter().flatten() {
        let Some((k, b)) = x["id"].as_u64().and_then(|i| all.get(i as usize)) else {
            continue;
        };
        let e = json!({"key": b.title, "lines": x["lines"]});
        if *k == "대처상황" {
            bs.push(e)
        } else {
            ac.push(e)
        }
    }
    // 넣을 상자 — 제목들(창 · 만들기는 제목으로 고른다)
    let picked: Vec<&str> = v["panels"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|i| i.as_u64().and_then(|i| m.panels.get(i as usize)))
        .map(|x| x.caption.as_str())
        .collect();
    let mut out = json!({"blocks": bs, "accidents": ac, "panels": picked});
    // 얼마나 바뀌나(검사 거친 뒤) — 창에 보일 수
    let mut m2 = m.clone();
    out["changed"] = json!(mois::polish(&mut m2, &out));
    tracing::info!(
        "[일일상황보고] AI 2쪽 다듬기 {}줄 · {usage}",
        out["changed"]
    );
    out["usage"] = usage;
    Ok(out)
}

/// 기상 글 다듬기 기본 프롬프트 — 일일 · 기상상황보고 · 카톡보고 · 상황판단회의 하나(PC 창 webui WX_PROMPT0 과 같은 글, 사용자 2026-12-16). 창의 ⚙ 에서 고친 것이 오면 그것
pub const PROMPT_WX: &str =
    "경상남도 재난안전 보고서(일일상황보고 · 기상상황보고 · 카톡보고 · 상황판단회의)의 기상 글 — 현황 · 날씨 전망 · 예상 강수량을 다듬는다.
- 부산 · 울산만 해당하는 내용은 뺀다. (예: \"부산, 울산 가끔 비\")
- \"경남서부내륙\"은 \"서부내륙\"으로 쓴다.
- \"경상남도\"는 \"도내\"로 쓴다.
- 특보 이름은 끝까지 쓴다: 풍랑주의 → 풍랑주의보, 강풍주의 → 강풍주의보
- 예상 강수량(prc) 줄은 경남 것만 남긴다 — 지역이 부산 · 울산뿐인 항목 · 줄은 빼고, \"부산, 울산, 경남\"처럼 섞이면 부산 · 울산만 지운다.
- 부산 · 울산 부분만 빼고, 남는 경남 부분의 강도(빗방울 · 0.1mm 미만 · 한때 비 · 가끔 비)와 때(오전까지 · 저녁까지 · 오후~모레)는 원문 글자 그대로 쓴다. 다른 지역의 강도나 때를 경남에 옮겨 붙이지 않는다.
  예: \"오늘 오전까지 울산 가끔 비, 부산, 경상남도 빗방울\" → \"오늘 오전까지 도내 빗방울\"(\"가끔 비\" 는 울산 것이라 함께 빠진다).
- 날씨 현상(빗방울 · 비 · 소나기 · 눈 · 안개 …)은 원문 낱말 그대로 쓴다 — 0.1mm 미만 빗방울을 소나기로 바꾸는 식으로 바꾸지 않는다.
- \"부울경\" 은 경남이 들어 있으니 빼지 않고 \"도내\" 로 쓴다.
- 원문에 없는 내용 · 지역 · 때 · 강도를 만들지 않는다. 확실하지 않으면 원문 그대로 둔다.
- 뜻 · 숫자 · 시각 · 날짜는 바꾸지 않고, 빠진 곳 때문에 어색해진 문장만 고친다.
- ○ · * 머리표와 줄바꿈은 그대로 둔다.";

/// 사용자들이 AI 에게 '이렇게 고쳐' 라고 한 말 — 서버에 쌓아 모든 PC 의 다듬기에 지킬 점으로 붙인다(사용자 2026-12-16 "기여할 수 있게")
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Lesson {
    /// 쌓은 때(YYYY-MM-DD HH:MM) — 지울 때 열쇠
    pub at: String,
    pub text: String,
}

/// 쌓는 말 수 · 한 말 길이 끝
const LESSONS_MAX: usize = 40;
const LESSON_CHARS: usize = 200;

pub fn lessons_path(app: &App) -> std::path::PathBuf {
    app.conf.config.join("wx_lessons.json")
}

pub fn lessons_read(path: &std::path::Path) -> Vec<Lesson> {
    std::fs::read(path)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

fn lessons_write(path: &std::path::Path, l: &[Lesson]) -> Result<(), String> {
    let tmp = path.with_extension("json.tmp");
    std::fs::write(
        &tmp,
        serde_json::to_vec_pretty(l).map_err(|e| e.to_string())?,
    )
    .and_then(|_| std::fs::rename(&tmp, path))
    .map_err(|e| format!("고친 말을 못 씀 — {e}"))
}

/// 하나 더 — 같은 말은 한 번만(맨 뒤로), 넘치면 오래된 것부터 버린다
pub fn lessons_add(path: &std::path::Path, text: &str, at: &str) -> Result<Vec<Lesson>, String> {
    let t: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let t: String = t.chars().take(LESSON_CHARS).collect();
    let mut l = lessons_read(path);
    if t.is_empty() {
        return Ok(l);
    }
    l.retain(|x| x.text != t);
    l.push(Lesson {
        at: at.into(),
        text: t,
    });
    let n = l.len().saturating_sub(LESSONS_MAX);
    l.drain(..n);
    lessons_write(path, &l)?;
    Ok(l)
}

/// 지우기 — 쌓은 때 · 글이 같은 것
pub fn lessons_del(path: &std::path::Path, at: &str, text: &str) -> Result<Vec<Lesson>, String> {
    let mut l = lessons_read(path);
    l.retain(|x| !(x.at == at && x.text == text));
    lessons_write(path, &l)?;
    Ok(l)
}

/// 시스템 프롬프트에 붙이는 '사용자들이 고친 말' 덩이. 없으면 빈 글
pub fn lessons_block(l: &[Lesson]) -> String {
    if l.is_empty() {
        return String::new();
    }
    let lines: Vec<String> = l.iter().map(|x| format!("- {}", x.text)).collect();
    format!(
        "\n\n담당자들이 전에 고쳐 달라고 한 말(이것도 따른다 — 단, 위 '꼭 지킬 것' 과 부딪히면 그쪽이 먼저):\n{}",
        lines.join("\n")
    )
}

/// ✨ 기상상황 다듬기 — `texts` {키: 글}(현황 · 오늘 · 내일) → `{texts, usage}`. 빈 글은 그대로.
/// `ask` 가 있으면 '말로 고치기' — 원문 · 지금 글(`prev`) · 고칠 말을 함께 보내 지금 글을 고치고, 공유를 고른 경우에만 그 말을 쌓는다(사용자 2026-12-16)
pub async fn polish_wx(
    app: &App,
    texts: &Value,
    prompt: &str,
    prev: &Value,
    ask: &str,
    share: bool,
) -> Result<Value, String> {
    let src: serde_json::Map<String, Value> = texts
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(_, v)| v.as_str().is_some_and(|s| !s.trim().is_empty()))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    if src.is_empty() {
        return Ok(json!({"texts": texts, "usage": {}}));
    }
    if crate::wiki_ai::api_key(app).is_empty() {
        return Err("서버에 AI 열쇠(ANTHROPIC_API_KEY)가 없음".into());
    }
    let p = if prompt.trim().is_empty() {
        PROMPT_WX
    } else {
        prompt
    };
    let keys: Vec<&String> = src.keys().collect();
    // 원문 충실 — 사용자가 고쳐 저장한 프롬프트에도 늘 덧붙인다(옛 프롬프트에 이 줄이 없어도)
    let lp = lessons_path(app);
    let lessons = lessons_block(&lessons_read(&lp));
    let ask = ask.trim();
    let how = if ask.is_empty() {
        "받은 JSON 의 키마다 다듬은 글을 같은 키로 — JSON 하나만 답한다."
    } else {
        "받은 것은 {원문, 지금 글, 고칠 말}. 담당자의 '고칠 말' 대로 '지금 글' 을 고친다(말과 상관없는 칸은 지금 글 그대로). 원문의 키마다 같은 키로 — JSON 하나만 답한다."
    };
    let system = json!([{"type": "text", "text": format!("{p}\n\n{WX_GUARD}{lessons}\n\n{how}")}]);
    let user = if ask.is_empty() {
        Value::Object(src.clone()).to_string()
    } else {
        let now: serde_json::Map<String, Value> = src
            .keys()
            .map(|k| {
                let t = prev[k.as_str()]
                    .as_str()
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| src[k].as_str().unwrap_or(""));
                (k.clone(), json!(t))
            })
            .collect();
        json!({"원문": src, "지금 글": now, "고칠 말": ask}).to_string()
    };
    let schema = json!({"type": "object", "additionalProperties": false, "required": keys,
        "properties": keys.iter().map(|k| ((*k).clone(), json!({"type": "string"}))).collect::<serde_json::Map<_, _>>()});
    let (text, usage) = crate::wiki_ai::call_with(
        app,
        system,
        &user,
        // 생각 단계 low — high 는 너무 오래 걸렸다(사용자 2026-12-16). 대신 기본은 원문 · 말로 고치기 · 답 검사
        json!({"effort": "low", "format": {"type": "json_schema", "schema": schema}}),
        &model(),
        8000,
    )
    .await?;
    let mut v: Value =
        serde_json::from_str(text.trim()).map_err(|e| format!("AI 답을 못 읽음 — {e}"))?;
    let fixed = wx_check(&src, &mut v);
    tracing::info!(
        "[일일상황보고] AI 기상상황 다듬기{} · 규칙 글로 바꾼 칸 {fixed:?} · {usage}",
        if ask.is_empty() {
            ""
        } else {
            "(말로 고치기)"
        }
    );
    let saved = save_instruction(&lp, ask, share);
    Ok(
        json!({"texts": v, "usage": usage, "fixed": fixed, "saved": saved, "once": !share && !ask.is_empty()}),
    )
}

fn save_instruction(lp: &std::path::Path, ask: &str, share: bool) -> bool {
    if !share || ask.is_empty() {
        false
    } else {
        let at = chrono::Local::now().format("%Y-%m-%d %H:%M").to_string();
        lessons_add(lp, ask, &at).is_ok()
    }
}

/// 기상 글 다듬기에 늘 붙이는 지킴 말 — 강도 · 때 · 숫자는 원문 그대로(사용자 2026-12-15 '오전까지 빗방울' 이 '저녁까지 가끔 비' 로)
const WX_GUARD: &str = "꼭 지킬 것:
- 원문에 없는 내용 · 때 · 강도 · 숫자를 만들지 않는다. 확실하지 않으면 원문 그대로 둔다.
- 부산 · 울산 부분만 빼고, 남는 경남 부분의 강도(빗방울 · 0.1mm 미만 · 한때 비 · 가끔 비)와 때(오전까지 · 저녁까지 · 오후~모레)는 원문 글자 그대로 쓴다.
- 날씨 현상(빗방울 · 비 · 소나기 · 눈 · 안개 …)은 원문 낱말 그대로 — 0.1mm 미만 빗방울을 소나기로 바꾸는 식으로 다른 현상으로 바꾸지 않는다.
- 원문에 없는 지역 · 문장을 더하지 않는다.
- '부울경' 은 경남이 들어 있으니 '도내' 로 쓴다.";

/// 원문에 없으면 AI 가 지어낸 것으로 보는 현상 · 강도 낱말(사용자 2026-12-15 '0.1mm 미만 빗방울' 이 '곳에 따라 소나기' 로)
const WX_WORDS: [&str; 14] = [
    "소나기",
    "빗방울",
    "진눈깨비",
    "눈날림",
    "우박",
    "뇌우",
    "천둥",
    "번개",
    "돌풍",
    "안개",
    "황사",
    "곳에 따라",
    "한때",
    "가끔",
];

/// 답에 원문에 없는 현상 낱말 · 지역(…내륙 · …해안 · …산지)이 생겼나
fn wx_new_words(raw: &str, got: &str) -> bool {
    if WX_WORDS.iter().any(|w| got.contains(w) && !raw.contains(w)) {
        return true;
    }
    let raw_ns: String = raw.chars().filter(|c| !c.is_whitespace()).collect();
    got.split(|c: char| !c.is_alphanumeric())
        .map(|w| w.trim_end_matches(['에', '은', '는', '과', '와', '의', '도', '서', '부', '터']))
        .filter(|w| ["내륙", "해안", "산지"].iter().any(|t| w.ends_with(t)))
        .any(|w| !raw_ns.contains(w))
}

/// AI 답 검사 — 원문에 없는 숫자(시각 · 강수량 · 날짜) · 현상 낱말 · 지역이 생긴 칸은 규칙 글로 바꾼다. 바꾼 칸 이름들
fn wx_check(src: &serde_json::Map<String, Value>, out: &mut Value) -> Vec<String> {
    let mut fixed = vec![];
    for (k, raw) in src {
        let raw = raw.as_str().unwrap_or("");
        let got = out[k].as_str().unwrap_or("").to_string();
        let have = nums(raw);
        let bad = got.trim().is_empty()
            || nums(&got).iter().any(|n| !have.contains(n))
            || wx_new_words(raw, &got);
        if bad {
            let rule = if k == "prc" {
                jaenan_core::notice::gn_precip(raw)
            } else {
                jaenan_core::notice::gn_rules(raw)
            };
            out[k.as_str()] = json!(rule);
            fixed.push(k.clone());
        }
    }
    fixed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 고친_말_쌓기_지우기() {
        let d = std::env::temp_dir().join(format!("wxl_{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("wx_lessons.json");
        assert!(!save_instruction(&p, "이번 문서에만", false));
        assert!(!p.exists());
        assert!(lessons_read(&p).is_empty());
        assert_eq!(lessons_block(&[]), "");
        lessons_add(&p, "  빗방울은   그대로 둬 ", "2026-12-16 09:00").unwrap();
        lessons_add(&p, "도내 대신 경남", "2026-12-16 09:01").unwrap();
        // 같은 말은 하나만(맨 뒤로)
        let l = lessons_add(&p, "빗방울은 그대로 둬", "2026-12-16 09:02").unwrap();
        assert_eq!(l.len(), 2);
        assert_eq!(l[1].text, "빗방울은 그대로 둬");
        assert!(lessons_block(&l).contains("- 도내 대신 경남"));
        let l = lessons_del(&p, "2026-12-16 09:01", "도내 대신 경남").unwrap();
        assert_eq!(l.len(), 1);
        for i in 0..50 {
            lessons_add(&p, &format!("말 {i}"), "t").unwrap();
        }
        assert_eq!(lessons_read(&p).len(), LESSONS_MAX);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn 기상_다듬기_답에_없는_숫자면_규칙_글로() {
        let src: serde_json::Map<String, Value> = serde_json::from_value(json!({
            "now": "오늘 오전(06~12시)까지 울산 한때 비 조금, 부산, 경상남도 0.1mm 미만 빗방울",
            "d1": "흐림"
        }))
        .unwrap();
        // now: 원문에 없는 18~21 이 생겼다 → 규칙 글, d1: 그대로
        let mut out = json!({"now": "오늘 저녁(18~21시)까지 도내 가끔 비", "d1": "흐림"});
        assert_eq!(wx_check(&src, &mut out), vec!["now".to_string()]);
        assert_eq!(out["now"], "오늘 오전(06~12시)까지 도내 0.1mm 미만 빗방울");
        assert_eq!(out["d1"], "흐림");
    }

    #[test]
    fn 기상_다듬기_답에_없는_현상_지역이면_규칙_글로() {
        let raw = "구름많음. 오늘 밤(18~24시)까지 부산과 울산, 오늘 밤부터 내일 이른새벽(00~03시) 사이 경남서부내륙 0.1mm 미만 빗방울";
        let src: serde_json::Map<String, Value> =
            serde_json::from_value(json!({"now": raw, "d1": "흐림"})).unwrap();
        let mut out = json!({
            "now": "구름많음. 오늘 밤부터 내일 이른새벽(00~03시) 사이 서부내륙 0.1mm 미만 빗방울\n 북서내륙에는 곳에 따라 소나기",
            "d1": "흐림"
        });
        assert_eq!(wx_check(&src, &mut out), vec!["now".to_string()]);
        assert!(!out["now"].as_str().unwrap().contains("소나기"));
        // 원문 낱말 · 지역만 쓴 답은 그대로
        let mut ok = json!({"now": "구름많음. 오늘 밤부터 내일 이른새벽(00~03시) 사이 서부내륙 0.1mm 미만 빗방울", "d1": "흐림"});
        assert!(wx_check(&src, &mut ok).is_empty());
    }

    fn it(sec: &str, label: &str, what: &str, raw: &str) -> Item {
        Item {
            id: format!("{label}{what}"),
            sec: sec.into(),
            label: label.into(),
            what: what.into(),
            people: "경상 1명".into(),
            money: if sec == "화재" {
                "3,000천원".into()
            } else {
                "-".into()
            },
            out: Some("10:00".into()),
            raw: vec![raw.into()],
            ..Default::default()
        }
    }

    fn items() -> Vec<Item> {
        vec![
            it(
                "구조",
                "교통사고",
                "1톤 트럭 대 승용차 충돌",
                "(교통사고) 함안군『1톤 트럭 대 승용차 충돌』",
            ),
            it(
                "화재",
                "차량",
                "남해고속도로 함안1터널 전",
                "(차량) 『남해고속도로 함안1터널 전』 K7(2010년식) 1대 전소",
            ),
            it(
                "구급",
                "심정지",
                "자택 내 쓰러짐",
                "(심정지) 『자택 내 쓰러짐』",
            ),
        ]
    }

    #[test]
    fn 숫자는_원문에_있어야_하고_가림은_이름만() {
        let v = items();
        let c = candidates(&v);
        assert_eq!(c.len(), 2, "자택 심정지는 미리 뺀다");
        let ans = json!({"rows": [
            {"id": 0, "kind": "교통사고", "body_public": ["2톤 트럭 대 승용차 충돌"], "body_internal": ["2톤 트럭 대 승용차 충돌"], "reason": "r", "flags": []},
            {"id": 1, "kind": "화   재", "body_public": ["○○고속도로 ○○터널 전 차량화재", "K7(2010년식) 1대 전소"],
             "body_internal": ["남해고속도로 함안1터널 전 차량화재", "K7(2010년식) 1대 전소"], "reason": "가장 큼", "flags": ["실명_가림"]}
        ], "rejected": [], "none": false});
        let p = parse_answer(&ans.to_string(), &c, 2).unwrap();
        assert_eq!(p.len(), 2);
        assert!(
            p[0].body.is_empty() && p[0].fixed.as_deref().unwrap().contains("'2'"),
            "지어낸 숫자 → 규칙 글"
        );
        assert_eq!(
            p[1].body[0], "남해고속도로 함안1터널 전 차량화재",
            "이름은 가리지 않는다(내용 칸은 원문 이름 그대로)"
        );
        assert!(!p[1].flags.iter().any(|f| f == "실명_가림"));
        // AI 가 내부용까지 가려 오면 원문 글로
        let pub_ = vec!["○○고속도로 ○○터널 전 차량화재".to_string()];
        assert!(check_row(c[1], &pub_, &pub_).unwrap().contains("가림"));
        let rs = rows(&v, &p);
        assert_eq!(
            rs.last().unwrap().body,
            " 남해고속도로 함안1터널 전 차량화재\n K7(2010년식) 1대 전소"
        );
        assert_eq!(
            rs[0].body, " 1톤 트럭 대 승용차 충돌",
            "떨어진 줄은 원문 글"
        );
    }

    #[test]
    fn 틀린_답은_통째로_버린다() {
        let v = items();
        let c = candidates(&v);
        assert!(parse_answer("모르겠습니다", &c, 0).is_err());
        let dup = json!({"rows": [{"id": 0, "kind": "", "body_public": ["a"], "body_internal": ["a"], "reason": "", "flags": []},
                                  {"id": 0, "kind": "", "body_public": ["a"], "body_internal": ["a"], "reason": "", "flags": []}],
                         "rejected": [], "none": false});
        assert!(parse_answer(&dup.to_string(), &c, 0).is_err());
        let ghost = json!({"rows": [{"id": 9, "kind": "", "body_public": ["a"], "body_internal": ["a"], "reason": "", "flags": []}], "rejected": [], "none": false});
        assert!(parse_answer(&ghost.to_string(), &c, 0).is_err());
    }

    #[test]
    fn 금칙어와_공개본_바꿔치기는_막는다() {
        let v = items();
        let c = candidates(&v);
        let ans = json!({"rows": [
            {"id": 0, "kind": "교통사고", "body_public": ["번개탄 피움"], "body_internal": ["번개탄 피움"], "reason": "", "flags": []},
            {"id": 1, "kind": "화   재", "body_public": ["전혀 다른 글", "K7(2010년식) 1대 전소"],
             "body_internal": ["남해고속도로 함안1터널 전 차량화재", "K7(2010년식) 1대 전소"], "reason": "", "flags": []}
        ], "rejected": [], "none": false});
        let p = parse_answer(&ans.to_string(), &c, 2).unwrap();
        assert!(p.iter().all(|x| x.body.is_empty()), "{p:?}");
        assert!(
            masked_of("○○마을 인근 창고", "다곡마을 인근 창고")
                && !masked_of("마을 창고", "다곡마을 인근 창고")
        );
        assert!(
            schema()["properties"]["rows"].is_object() && PROMPT.contains("[가장 중요한 규칙]")
        );
    }
}
