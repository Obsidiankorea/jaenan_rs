"use strict";
/* 새 런처 화면 — 자료 · 실행은 파이썬(webui/app.py Api, window.pywebview.api). 브라우저로 그냥 열면(api 없음) 보기용 가짜 자료로 그린다. */
const $ = id => document.getElementById(id);
const esc = s => String(s ?? "").replace(/[&<>"]/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c]));
// 스방 서버에 닿지 않는 PC(일반 인터넷, init.bangjae=false) — 스방 선택지를 숨긴다. 내부망이면 보인다
window.BJ = true;
const S = { all: [], view: "all", tab: "all", q: "", jobs: {}, alerts: [], cur: null, eng: { engine: "pyhwpx", pc: [] }, pick: new Set() };
/* 기상 글 ✨ 다듬기 프롬프트 — 일일 · 기상상황보고 · 카톡보고 · 상황판단회의가 하나를 같이 쓴다(저장 키 wx_prompt, 사용자 2026-12-16 '프롬프트는 통일').
   서버 기본값(server/src/daily_ai.rs PROMPT_WX)과 같은 글. 예전 창마다의 기본 글이 저장돼 있으면 새 기본으로 본다 */
const WX_PROMPT0 = `경상남도 재난안전 보고서(일일상황보고 · 기상상황보고 · 카톡보고 · 상황판단회의)의 기상 글 — 현황 · 날씨 전망 · 예상 강수량을 다듬는다.
- 부산 · 울산만 해당하는 내용은 뺀다. (예: "부산, 울산 가끔 비")
- "경남서부내륙"은 "서부내륙"으로 쓴다.
- "경상남도"는 "도내"로 쓴다.
- 특보 이름은 끝까지 쓴다: 풍랑주의 → 풍랑주의보, 강풍주의 → 강풍주의보
- 예상 강수량(prc) 줄은 경남 것만 남긴다 — 지역이 부산 · 울산뿐인 항목 · 줄은 빼고, "부산, 울산, 경남"처럼 섞이면 부산 · 울산만 지운다.
- 부산 · 울산 부분만 빼고, 남는 경남 부분의 강도(빗방울 · 0.1mm 미만 · 한때 비 · 가끔 비)와 때(오전까지 · 저녁까지 · 오후~모레)는 원문 글자 그대로 쓴다. 다른 지역의 강도나 때를 경남에 옮겨 붙이지 않는다.
  예: "오늘 오전까지 울산 가끔 비, 부산, 경상남도 빗방울" → "오늘 오전까지 도내 빗방울"("가끔 비" 는 울산 것이라 함께 빠진다).
- 날씨 현상(빗방울 · 비 · 소나기 · 눈 · 안개 …)은 원문 낱말 그대로 쓴다 — 0.1mm 미만 빗방울을 소나기로 바꾸는 식으로 바꾸지 않는다.
- "부울경" 은 경남이 들어 있으니 빼지 않고 "도내" 로 쓴다.
- 원문에 없는 내용 · 지역 · 때 · 강도를 만들지 않는다. 확실하지 않으면 원문 그대로 둔다.
- 뜻 · 숫자 · 시각 · 날짜는 바꾸지 않고, 빠진 곳 때문에 어색해진 문장만 고친다.
- ○ · * 머리표와 줄바꿈은 그대로 둔다.`;
const WX_PROMPT_OLD = `- 부산 · 울산만 해당하는 내용은 뺀다. (예: "부산, 울산 가끔 비")
- "경남서부내륙"은 "서부내륙"으로 쓴다.
- "경상남도"는 "도내"로 쓴다.
- 특보 이름은 끝까지 쓴다: 풍랑주의 → 풍랑주의보
- 예상 강수량(prc) 줄은 경남 것만 남긴다 — 지역이 부산 · 울산뿐인 항목 · 줄은 빼고, "부산, 울산, 경남"처럼 섞이면 부산 · 울산만 지운다.
- 부산 · 울산 부분만 빼고, 남는 경남 부분의 강도(빗방울 · 0.1mm 미만 · 한때 비 · 가끔 비)와 때(오전까지 · 저녁까지 · 오후~모레)는 원문 글자 그대로 쓴다. 다른 지역의 강도나 때를 경남에 옮겨 붙이지 않는다.
  예: "오늘 오전까지 울산 가끔 비, 부산, 경상남도 빗방울" → "오늘 오전까지 도내 빗방울"("가끔 비" 는 울산 것이라 함께 빠진다).
- "부울경" 은 경남이 들어 있으니 빼지 않고 "도내" 로 쓴다.
- 원문에 없는 내용 · 때 · 강도를 만들지 않는다. 확실하지 않으면 원문 그대로 둔다.
- 뜻 · 숫자 · 시각 · 날짜는 바꾸지 않고, 빠진 곳 때문에 어색해진 문장만 고친다.
- ○ · * 머리표와 줄바꿈은 그대로 둔다.`;
const wxPrompt = s => !s || s.split("\n").slice(1).join("\n").trim() === WX_PROMPT_OLD ? WX_PROMPT0 : s;
/* 기상 글 '말로 고치기'(사용자 2026-12-16) — ✨ 다듬은 글 아래 입력칸. 기본은 이번만, 명시적으로 고른 경우에만 공통 지시로 저장 */
const wxAskH = WX => `<div class="wask"><input class="wq" placeholder="AI에게 고칠 말 — 예: 오전까지 빗방울은 그대로 둬" value="${esc(WX.askDraft || "")}"><button class="btn sm" data-wq>✨ 고치기</button></div><label class="wscope"><input type="checkbox" data-share> 다음부터 모든 PC에도 적용</label>`;
const wxAskBind = (b, go, WX, restore) => {
  const i = b.querySelector(".wq"), bt = b.querySelector("[data-wq]"); if (!i) return;
  const run = () => { const s = i.value.trim(); if (!s || WX.busy) return; WX.askDraft = s; go(s, b.querySelector("[data-share]").checked); };
  if (WX.previous) {
    const undo = document.createElement("button");
    undo.className = "btn sm"; undo.textContent = "글 되돌리기";
    undo.title = "직전 AI 요청 전의 문구를 복원합니다. 공유한 지시는 설정에서 지울 수 있습니다.";
    undo.onclick = () => {
      if (WX.busy) return;
      Object.assign(WX, WX.previous); WX.previous = null;
      restore();
    };
    bt.after(undo);
  }
  bt.onclick = run; i.oninput = () => WX.askDraft = i.value;
  i.onkeydown = e => { if (e.key === "Enter" && !e.isComposing) { e.preventDefault(); run(); } };
};
/* ⚙ 프롬프트 칸 아래 — 쌓인 '고친 말' 목록 · 지우기 */
const wxLessons = async (pe, P) => {
  let box = pe.querySelector(".dles"); if (!box) { box = document.createElement("div"); box.className = "dles"; pe.appendChild(box); }
  const draw = l => {
    box.innerHTML = `<div class="hint" style="margin:10px 0 4px">담당자들이 AI에게 고쳐 달라고 한 말 — 모든 PC의 다듬기에 함께 씁니다${l.length ? "" : " (아직 없음)"}</div>`
      + l.slice().reverse().map(x => `<div class="dlr"><span>${esc(x.text)}</span><i>${esc(x.at)}</i><button class="dib sm" title="지우기">✕</button></div>`).join("");
    [...box.querySelectorAll(".dlr button")].forEach((b, n) => {
      const x = l[l.length - 1 - n];
      b.onclick = async () => { try { const r = await P("고친말", { op: "del", at: x.at, text: x.text }); if (r?.ok === false) throw new Error(r.error); draw(r.lessons || []); } catch (er) { toast(`못 지움 — ${esc(er?.message || er)}`, 5000); } };
    });
  };
  box.innerHTML = `<div class="hint" style="margin-top:10px">고친 말 불러오는 중…</div>`;
  try { const r = await P("고친말", { op: "list" }); if (r?.ok === false) throw new Error(r.error); draw(r.lessons || []); }
  catch (er) { box.innerHTML = `<div class="hint" style="margin-top:10px">고친 말을 못 불러옴 — ${esc(er?.message || er)}</div>`; }
};
let GROUPS = ["재난상황과", "풍수해", "기후재난", "그림 · 움짤"];   // 서식 폴더를 새로 만들면 boot 가 탭을 더한다

/* 가짜 자료(브라우저 미리보기) — 파이썬이 없을 때만 */
/* 왼쪽 메뉴 아이콘 — 그림 글자(이모지) 말고 다른 메뉴와 같은 선 아이콘 */
const SIDE_IC = {
  dashboard: `<svg viewBox="0 0 24 24"><rect x="3" y="3" width="8" height="10" rx="1.5"/><rect x="13" y="3" width="8" height="6" rx="1.5"/><rect x="13" y="11" width="8" height="10" rx="1.5"/><rect x="3" y="15" width="8" height="6" rx="1.5"/></svg>`,
  watch: `<svg viewBox="0 0 24 24"><path d="M2 12s3.6-7 10-7 10 7 10 7-3.6 7-10 7S2 12 2 12z"/><circle cx="12" cy="12" r="3"/></svg>`,
};
const FAKE = {
  init: () => ({ now: "202611240600", version: "미리보기", features: [
    { key: "weather", name: "기상상황보고", icon: "🌤️", desc: "HWP 기상상황보고 서식 작성", group: "재난상황과", ext: "hwp", tasks: [] },
    { key: "daily", name: "일일상황보고", icon: "📄", desc: "HWP 일일상황보고 서식 작성 · 06시 기온·강수량", group: "재난상황과", ext: "hwp", tasks: [{ key: "temponly", name: "06시 기온·강수량 입력" }] },
    { key: "kakao", name: "카톡보고", icon: "💬", desc: "카카오톡용 텍스트 보고서", group: "재난상황과", ext: "png", gui: true, tasks: [] },
    { key: "nature", name: "호우 대처상황 보고", icon: "🌧️", desc: "특보 이력 · 기상전망 · 강우 현황 · 레이더", group: "풍수해", ext: "hwp", tasks: [] },
    { key: "alertimg", name: "특보이미지", icon: "🗺️", desc: "기상특보 모자이크 이미지 · 빠른확인", group: "그림 · 움짤", ext: "png", gui: true, tasks: [] },
    { key: "emergency", name: "긴급보고서", icon: "🚨", desc: "호우 등 긴급 상황보고 · 예측·실측·종합·움짤", group: "그림 · 움짤", ext: "png", gui: true, tasks: [] },
    { key: "dashboard", name: "대시보드", icon: "📊", desc: "경남 기상 대시보드 켜기·열기", side: true, gui: true, tasks: [] },
    { key: "watch", name: "감시모드", icon: "👁️", desc: "초단기예측 시우량·기상특보 감시", side: true, gui: true, tasks: [] }],
    server: [
      { key: "meeting", name: "상황판단회의", group: "풍수해", ext: "hwp", server: true, desc: "기상전망 · 예상강우 · 특보 + 중점 유의사항 · 조치계획", opts: [{ k: "kinds", label: "재난 종류", type: "multi", values: ["호우", "태풍", "강풍", "풍랑", "대설", "한파", "폭염"], default: ["호우"] }, { k: "title", label: "회의 제목", type: "text", hint: "비우면 「기간 종류 대비」" }, { k: "start", label: "기간 시작", type: "dt", hint: "비우면 전일 00시" }, { k: "end", label: "기간 끝", type: "dt", hint: "비우면 지금" }, {k: "rain_src", label: "강우 · 풍속 자료", type: "choice", values: [["kma", "기상청 AWS"], ["bangjae", "스방"]], default: "kma", hint: "강우 현황 · 순간최대 풍속 표 — 스방 = 스마트방재 [보고서 › 강우/강풍] 시군 기간누적 · 강풍(행망에서만, 못 받으면 기상청 AWS 로 채우고 알림) · 기상청 AWS = 시군 대표 지점"}, { k: "place", label: "회의 장소", type: "text", hint: "비우면 자연재난과" }, { k: "chair", label: "회의주재", type: "text", hint: "비우면 자연재난과장" }, { k: "attend", label: "참석대상", type: "text", hint: "비우면 자연재난과, 재난상황과, 도로과" }] },
      { key: "outlook", name: "기상전망보고", group: "풍수해", ext: "hwp", server: true, desc: "통보문 · 예상 강수량 · 3시간 강수량 분포도(사흘)", opts: [{ k: "title", label: "제목", type: "text" }] },
      { key: "typhoon", name: "태풍 예상경로보고", group: "풍수해", ext: "hwp", server: true, desc: "태풍 표 · 진로도 · 이름 뜻 · 예상진로 비교", opts: [{ k: "title", label: "제목", type: "text" }, { k: "typ", label: "태풍 번호", type: "int", hint: "비우면 진행 중인 태풍" }] },
      { key: "typhoon_brief", name: "태풍 4기관 브리핑", group: "풍수해", ext: "html", server: true, desc: "휴대폰으로 보는 예상진로 · 반경 · 경남 강풍권 시간(HTML 한 파일). 태풍이 있을 때만 — 없으면 [샘플 보기]", opts: [{ k: "typ", label: "태풍 번호", type: "int", hint: "비우면 진행 중인 태풍" }] },
      { key: "winter", name: "기상 전망 보고", group: "기후재난", ext: "hwp", server: true, desc: "통보문 종합 · 특보 · 그림 셋 · 이틀 최저/최고", opts: [{ k: "title", label: "제목", type: "text" }] },
      { key: "winter5", name: "상세 기상 전망 보고", group: "기후재난", ext: "hwp", server: true, desc: "통보문 · 특보 · 기온 분포도 · 닷새 최저/최고", opts: [{ k: "at", label: "기준 시각", type: "dt", hint: "처음엔 오늘 11:00 — 날짜나 시만 눌러 고치세요" }, { k: "title", label: "제목", type: "text" }, { k: "dist", label: "기온 분포도", type: "choice", values: [["auto", "자동"], ["cmt", "날씨해설 그림"], ["six", "6칸 합성"]], default: "auto", hint: "자동 = 날씨해설 그림(예전 글까지 찾음) → 없으면 단기예보 최저 · 최고 6칸 합성" }] },
      { key: "cold", name: "한파 대처상황 보고", group: "기후재난", ext: "hwp", server: true, desc: "한파특보 표 · 예보 기온 범위 · 그림 셋", opts: [{ k: "start", label: "기간 시작", type: "date", hint: "제목의 기간 — 고르면 제목이 바뀝니다" }, { k: "end", label: "기간 끝", type: "date" }, { k: "title", label: "제목", type: "text" }, { k: "stage", label: "위기경보 칸", type: "text" }] },
      { key: "snow", name: "대설 대처 상황 보고", group: "기후재난", ext: "hwp", server: true, desc: "특보 · 24시간 신적설 · 강수형태 분포도", opts: [{ k: "start", label: "기간 시작", type: "date", hint: "제목의 기간 — 고르면 제목이 바뀝니다" }, { k: "end", label: "기간 끝", type: "date" }, { k: "title", label: "제목", type: "text" }] }] }),
  alerts: () => ({ ok: true, items: [{ name: "호우경보", regions: ["거제", "통영"], warn: true }, { name: "호우주의보", regions: ["창원", "고성", "남해"], warn: false }, { name: "강풍주의보", regions: ["남해", "거제", "통영"], warn: false }, { name: "폭염중대경보", regions: ["밀양", "창녕"], warn: true }, { name: "폭염경보", regions: ["함안", "의령", "합천"], warn: true }, { name: "폭염주의보", regions: ["진주", "산청"], warn: false }] }),
  job_logs: () => [
    { file: "20261126_091200_snow.json", key: "snow", name: "대설대처상황보고", start: "2026-11-26 09:12:00", state: "done", took: 57, files: ["대설대처상황보고.hwp"], base: "202611260900",
      basis: [{ name: "현재기온(스방)", at: "11.26. 09시 정시" }, { name: "신적설 분포도", at: "11.26. 09시" }, { name: "동네예보 통보문", at: "11.26. 05:00 발표" }],
      warn: [{ label: "AWS 관측", fail: 1, total: 2, why: "ReadTimeout" }] },
    { file: "20261126_085000_meeting.json", key: "meeting", name: "상황판단회의", start: "2026-11-26 08:50:00", state: "fail", took: 12, text: "RuntimeError: 서식을 못 찾았습니다", basis: [], warn: [] },
    { file: "20261126_080000_weather.json", key: "weather", name: "기상상황보고", start: "2026-11-26 08:00:00", state: "done", took: 31, basis: [], warn: [] }],
  job_log: n => "09:12:00 [서버] 대설대처상황보고 시작\n09:12:12 [기상청 길] 기상 서버 안 됨(ReadTimeout)\n09:12:52 sd_day 받음\n09:12:57 다 됐다",
  recent: () => [{ path: "a", name: "재난안전 일일상황보고(11.23.일 06시 기준).hwpx", ext: "hwpx", mtime: Date.now() / 1000 - 86400 }, { path: "b", name: "강수현황 종합 1장.png", ext: "png", mtime: Date.now() / 1000 - 40000 }],
  stop: id => { setTimeout(() => ui.ev({ t: "job", id, state: "stop", took: 1 }), 400); return true; },
  run: () => { const id = Math.round(Math.random() * 1e6); setTimeout(() => ui.ev({ t: "job", id, name: "미리보기", state: "run" }), 50); setTimeout(() => ui.ev({ t: "job", id, state: "done", took: 3, files: [] }), 2500); return id; },
  engine: v => ({ engine: v || "pyhwpx", want: v || "pyhwpx", rhwp: [true, "준비됨"], pc: ["daily", "nature", "weather"] }),
  phrases: () => ({ 유의사항: [{ text: "산사태 우려 지역에 대한 **선제적 대피 판단 추진 및 대피 철저**", kinds: ["호우", "태풍"], subs: [] }, { text: "해안가 강풍·풍랑 대비 **선박 결박·인양**", kinds: ["강풍", "풍랑", "태풍"], subs: [] }, { text: "○○ 지역 배수시설 점검", kinds: ["호우"], subs: [] }],
    조치계획: [{ text: "**재난 상황 신속 전파 및 피해예방 홍보** 실시", kinds: ["호우", "태풍", "강풍"], subs: ["- 재난문자 발송"] }] }),
  templates: k => [{ 판: "로컬", name: `02_${k}.template`, path: "a", now: true }, { 판: "서버", name: `02_${k}.template`, path: "b", now: false }], open_template: () => ({ ok: true }),
  maximize: on => on ?? true, wiki: () => fetch("wiki.sample.json").then(r => r.ok ? r.json() : { err: "미리보기 — 위키 자료 없음" }).catch(() => ({ err: "미리보기 — 위키 자료 없음" })),
  wiki_ai_ready: () => ({ ok: true, model: "미리보기" }),   // 위키 [AI 편집] 미리보기 — 실제는 서버 AI(server/wiki_ai.py)
  wiki_ai_edit: q => new Promise(r => setTimeout(() => r({ ok: true, sources: [{ id: "위기경보와 비상단계", path: "대응/풍수해/체계/위기경보와 비상단계.md", summary: "단계표", score: 12 }], note: `(미리보기) 「${q}」 — 가짜 답입니다.`,
    warnings: ["미리보기 경고 예시"], usage: { sec: 1.2, model: "미리보기" },
    edits: [{ path: "대응/풍수해/체계/위기경보와 비상단계.md", new: false, sha: "x", why: "읽는 법에 한 문장 추가", old: Array.from({ length: 30 }, (_, i) => `줄 ${i + 1}`).join("\n") + "\n", text: Array.from({ length: 30 }, (_, i) => i === 14 ? "줄 15 (고침)\n새로 덧붙인 줄" : `줄 ${i + 1}`).join("\n") + "\n" }] }), 900)),
  wiki_save: () => new Promise(r => setTimeout(() => r({ ok: true, sha: "y", requested: true }), 400)),
  typhoon_now: () => ({ ok: true, list: [] }), brief_sample: s => ({ ok: true, name: "태풍4기관브리핑_샘플.html" }),
  open_file: () => false, open_folder: () => {},
};
const API = new Proxy({}, { get: (_, k) => (...a) => window.pywebview?.api ? window.pywebview.api[k](...a) : Promise.resolve(FAKE[k] ? FAKE[k](...a) : null) });

/* 기준 일시 — YYYYMMDDHHMM ↔ datetime-local */
const toLocal = t => `${t.slice(0, 4)}-${t.slice(4, 6)}-${t.slice(6, 8)}T${t.slice(8, 10)}:${t.slice(10, 12)}`;
const fromLocal = v => v.replace(/\D/g, "").slice(0, 12);
const pad = n => String(n).padStart(2, "0");
/* 기준 — 손으로 고치지 않았으면 늘 지금(켜 둔 채 덮었다 열어도 켤 때 시각에 멈추지 않게) */
const baseT = () => { if (!S.pinned) $("dt").value = toLocal(nowT()); return fromLocal($("dt").value); };
/* 일일상황보고 기준 — 만들기(core dates::daily_tm)와 같게: 04시 전이면 전날 06시(새벽엔 그날 보고서, 사용자 2026-12-15) (2026-12-13 — 창은 12.13, 만들기는 12.12 로 어긋나 고른 파일을 버렸다) */
const dailyT = () => { const t = baseT(); if (+t.slice(8, 10) >= 4) return t.slice(0, 8) + "0600";
  const d = new Date(+t.slice(0, 4), +t.slice(4, 6) - 1, +t.slice(6, 8) - 1); const z = n => String(n).padStart(2, "0");
  return `${d.getFullYear()}${z(d.getMonth() + 1)}${z(d.getDate())}0600`; };
const nowT = () => { const d = new Date(); return `${d.getFullYear()}${pad(d.getMonth() + 1)}${pad(d.getDate())}${pad(d.getHours())}${pad(d.getMinutes())}`; };

/* 실제 보고서 첫 쪽 — 자연재난과 보고서 서식 견본 한글 파일의 미리보기(PrvImage)를 뽑아 둔 것 */
const REAL = new Set(["weather", "daily", "emergency", "outlook", "rainfc", "meeting", "nature", "typhoon", "typhoon_brief", "winter", "winter5", "snow", "cold", "respond",
  "kakao", "alertimg", "combo", "gif", "rain", "forecast"]);   // typhoon_brief = 샘플 브리핑 화면 · 그림 카드 = 지난 호우(07.19 21:17 저장본)로 실제 만든 그림
function thumb(r) {
  if (REAL.has(r.key)) return `<div class="real"><img src="thumbs/${r.key}.${r.key === "gif" ? "gif" : "jpg"}" alt="" loading="lazy"></div>`;   // 움짤은 움직이는 그대로
  if (r.ext !== "hwp") return `<div class="pic"></div>`;
  const map = /nature|outlook|winter|cold|snow|typhoon|meeting/.test(r.key);
  return `<div class="pg"><i class="t"></i><i></i><i class="s"></i>${map ? '<i class="m"></i>' : '<i class="b"></i>'}<i></i><i class="s"></i><i></i></div>`;
}
function card(r) {
  const tag = r.ext === "hwp" || r.key === "emergency" ? "hwp" : r.ext === "html" ? "html" : r.ext === "gif" ? "gif" : "png";   // 긴급보고서는 HWP 한 장(행망 시험 2026-11-27)
  return `<div class="card${S.pick.has(r.key) ? " picked" : ""}${cardBusyCls(r)}" data-k="${esc(r.key)}" tabindex="0" role="button" aria-label="${esc(r.name)} 옵션">
    <div class="th">${thumb(r)}</div>
    <div class="cb"><b><span class="tag ${tag}">${tag.toUpperCase()}</span>${esc(r.name)}</b><p>${esc(r.desc)}</p>
      <div class="cf">${r.gui || (!r.server && r.ext !== "hwp") ? '<span class="where"><i></i>이 PC</span>' : `<span class="where"><i${r.server ? ' class="s"' : ""}></i>${r.server || (S.eng.engine === "rhwp" && S.eng.pc.includes(r.key)) ? `${S.eng.engine} · 이 PC` : "이 PC (한글)"}</span>`}
        <span class="sp"></span>${r.key === "weather" ? `<button class="mk w17" data-w17="${esc(r.key)}" title="오늘 17시 발표(통보문 · 단기예보)가 기상청 API 에 다 올라올 때까지 1분마다 확인하고, 올라오면 바로 만듭니다(최대 60분 · 기준 17:00)">17시 대기</button>` : ""}${r.key === "kakao" ? `<button class="mk w17" data-w05="kakao" title="05시 전이면 05:00 까지 기다렸다가 05시 관측이 기상청 API 에 올라오면 바로 만듭니다(30초마다 · 최대 15분 · 기준 05:00). 06시 넘어 누르면 바로 만듭니다">05시 대기</button>` : ""}<button class="mk" data-mk="${esc(r.key)}" title="${["daily", "weather", "kakao"].includes(r.key) ? "저장된 옵션대로 바로 만들기(창 없이)" : r.gui ? "옵션 열기" : "기본 옵션으로 바로 만들기"}" aria-label="${esc(r.name)} 바로 만들기"><svg viewBox="0 0 24 24"><path d="m7 4 13 8-13 8z"/></svg></button></div></div></div>`;
}
function draw() {
  const g = S.tab, q = S.q.trim();
  const list = S.all.filter(r => !r.side && (g === "all" || r.group === g) && (!q || (r.name + r.desc).includes(q)))
    .sort((a, b) => (GROUPS.indexOf(a.group) - GROUPS.indexOf(b.group)) || ((a.ord ?? 99) - (b.ord ?? 99)));   // 묶음 → 서식 연번
  $("grid").innerHTML = list.map(card).join("") || `<div class="empty">찾는 보고서가 없습니다.</div>`;
  const n = k => S.all.filter(r => !r.side && (k === "all" || r.group === k)).length;
  $("tabs").innerHTML = ["all", ...GROUPS].map(k => `<button data-g="${k}" class="${S.tab === k ? "on" : ""}">${k === "all" ? "전체" : k}<i>${n(k)}</i></button>`).join("");
  document.querySelectorAll("[data-c]").forEach(e => e.textContent = n(e.dataset.c));
}

async function loadAlerts() {
  S.alAt = Date.now();
  const t0 = performance.now(), r = await API.alerts(baseT());
  S.alerts = r?.items || [];
  $("c-kma").className = r?.ok ? "" : "w"; $("c-kma-t").textContent = r?.ok ? `${((performance.now() - t0) / 1000).toFixed(1)}s` : "실패"; drawLights();
  $("al-t").textContent = r?.ok ? `${$("dt").value.slice(11)} 기준` : "못 받음";
  drawAlerts(r);
}
/* 경남 특보 — 특보 종류마다 색, 단계는 무늬(주의보 빗금 · 경보 칠 · 중대경보 칠 + 격자).
   칩은 거르개: 처음엔 전부(겹쳐 보인다), 하나를 누르면 그것만, 더 누르면 더하기 · 빼기, [전체 보기]로 되돌리기 */
const AL_C = { 호우: "#3b82f6", 강풍: "#14b8a6", 대설: "#a78bfa", 한파: "#22d3ee", 폭염: "#f97316", 건조: "#d4a24c",
  태풍: "#ec4899", 풍랑: "#6366f1", 황사: "#b08d57", 폭풍해일: "#0ea5e9", 지진해일: "#ef4444" };
const AL_LV = { 주의보: 1, 경보: 2, 중대경보: 3 };
const LV_N = ["", "주의보", "경보", "중대경보"];
function alParse(name) { const m = /^(.*?)(중대경보|경보|주의보)$/.exec(name || ""); return m ? { t: m[1] || name, lv: AL_LV[m[2]] } : { t: name, lv: 1 }; }
function alTypes() {
  const T = new Map();
  for (const a of S.alerts) {
    const { t, lv } = alParse(a.name);
    if (!T.has(t)) T.set(t, { t, lv: 0, by: {}, items: [] });
    const e = T.get(t);
    e.lv = Math.max(e.lv, lv); e.items.push(a);
    for (const g of a.regions) { const k = g.replace(/(시|군)$/, ""); e.by[k] = Math.max(e.by[k] || 0, lv); }
  }
  return [...T.values()].sort((x, y) => y.lv - x.lv || x.t.localeCompare(y.t));
}
function drawAlerts(r) {
  const ts = S.alT = alTypes();
  if (S.alSel) { for (const t of [...S.alSel]) if (!ts.some(x => x.t === t)) S.alSel.delete(t); if (!S.alSel.size) S.alSel = null; }
  const on = t => !S.alSel || S.alSel.has(t);
  const 줄 = x => x.items.map(a => `${a.name.slice(x.t.length)} ${a.regions.slice(0, 3).join("·")}${a.regions.length > 3 ? ` 외 ${a.regions.length - 3}` : ""}`).join(" / ");
  $("al").innerHTML = ts.length
    ? ts.map(x => `<button class="chip al${on(x.t) ? " on" : ""}" data-al="${esc(x.t)}" style="--c:${AL_C[x.t] || "#94a3b8"}" aria-pressed="${on(x.t)}"
        title="${esc(x.items.map(a => `${a.name}: ${a.regions.join(" · ")}`).join(" | "))}"><i></i><b>${esc(x.t)}</b><em>${esc(줄(x))}</em></button>`).join("")
      + (S.alSel ? `<button class="chip g al-all" data-al="*">전체 보기</button>` : "")
    : `<span class="chip g">${r?.ok === false ? esc(r?.err || "특보를 못 받았습니다") : "발효 중인 특보 없음"}</span>`;
  drawMap(); window.MG?.refresh();
}
$("al").onclick = e => {
  const b = e.target.closest("[data-al]"); if (!b) return;
  const t = b.dataset.al, all = (S.alT || []).map(x => x.t);
  if (t === "*") S.alSel = null;
  else if (!S.alSel) S.alSel = new Set([t]);                       // 전부 → 그것만
  else { S.alSel.has(t) ? S.alSel.delete(t) : S.alSel.add(t); if (!S.alSel.size || S.alSel.size === all.length) S.alSel = null; }
  drawAlerts();
};
function drawMap() {
  const M = window.GN_MAP, svg = $("gnmap"); if (!M || !svg) return;
  const ts = (S.alT || []).filter(x => !S.alSel || S.alSel.has(x.t));
  const ang = [45, -45, 0, 90];
  const defs = ts.map((x, i) => { const c = AL_C[x.t] || "#94a3b8", a = ang[i % 4];
    return `<pattern id="al${i}-1" width="5" height="5" patternUnits="userSpaceOnUse" patternTransform="rotate(${a})"><rect width="5" height="5" fill="${c}" fill-opacity=".14"/><line x1="0" y1="0" x2="0" y2="5" stroke="${c}" stroke-width="1.8"/></pattern>`
      + `<pattern id="al${i}-3" width="4" height="4" patternUnits="userSpaceOnUse"><rect width="4" height="4" fill="${c}"/><path d="M0 0L4 4M4 0L0 4" stroke="#000" stroke-opacity=".38" stroke-width=".9"/></pattern>`; }).join("");
  const gn = M.r.filter(r => !r.nb);                                  // 부산 · 울산은 그리지 않는다
  const lay = ts.map((x, i) => gn.filter(r => x.by[r.n]).map(r => { const lv = x.by[r.n], c = AL_C[x.t] || "#94a3b8";
    return lv === 2 ? `<path d="${r.d}" fill="${c}" fill-opacity=".7"/>` : `<path d="${r.d}" fill="url(#al${i}-${lv})"/>`; }).join("")).join("");
  const hit = new Set(ts.flatMap(x => Object.keys(x.by)));
  svg.innerHTML = `<defs>${defs}</defs>`
    + gn.map(r => `<path d="${r.d}" class="base"/>`).join("") + lay
    + gn.map(r => `<path d="${r.d}" class="edge"><title>${esc(r.n)}${hit.has(r.n) ? " — " + esc(ts.filter(x => x.by[r.n]).map(x => x.t + LV_N[x.by[r.n]]).join(" · ")) : ""}</title></path>`).join("")
    + gn.map(r => `<text x="${r.lx}" y="${r.ly}" class="${hit.has(r.n) ? "on" : ""}">${esc(r.n)}</text>`).join("");
  if (!svg.dataset.vb) { try { const b = svg.getBBox(); if (b.width) svg.dataset.vb = `${(b.x - 2).toFixed(1)} ${(b.y - 2).toFixed(1)} ${(b.width + 4).toFixed(1)} ${(b.height + 4).toFixed(1)}`; } catch {} }
  svg.setAttribute("viewBox", svg.dataset.vb || `0 0 ${M.w} ${M.h}`);
}
/* 연결 — 쓰는 기상 서버(주소 그대로: gisang.day · report.gisang.day). 설정에서 서버를 쓰지 않으면 줄이 없다 */
async function loadServers() {
  const r = await API.servers().catch(() => null);
  $("c-srv").innerHTML = (r || []).map(s => `<div title="${esc(s.use)} — ${esc(s.url)}"><i class="${s.ok ? "" : "w"}"></i>${esc(s.host)}<span>${s.ok ? `${s.sec.toFixed(1)}s` : "실패"}</span></div>`).join("");
  drawLights();
}
/* 카드 그림이 솟을 높이 — 보이는 목록 위끝(위 띠 아래)까지 남은 자리만큼, 104px 까지 */
function lift(c) {
  const img = c.querySelector(".th .real img"); if (!img) return;
  const top = document.querySelector(".body").getBoundingClientRect().top, room = c.querySelector(".th .real").getBoundingClientRect().top - top - 6;
  c.style.setProperty("--lift", Math.max(0, Math.min(104, room)) + "px");
}
document.addEventListener("mouseover", e => { const c = e.target.closest?.(".card"); if (c && !c.contains(e.relatedTarget)) lift(c); });
document.addEventListener("focusin", e => { const c = e.target.closest?.(".card"); if (c) lift(c); });
/* 왼쪽 위 신호등 — 연결(기상청 API허브 · 보고서 엔진 · 기상 서버)마다 불 하나. 되면 초록, 안 되면(아직 모름 포함) 꺼짐. 누르면 자세히 */
function drawLights() {
  const rows = [...$("connpop").querySelectorAll(":scope > div:not(#c-srv), :scope > .eng, #c-srv > div")].filter(e => e.querySelector("i"));
  const items = rows.map(e => { const i = e.querySelector("i"), t = e.querySelector("span")?.textContent || "";
    return { name: e.textContent.replace(t, "").trim(), ok: !i.classList.contains("w") && t && t !== "—" && t !== "실패", t }; });
  $("lt").innerHTML = items.map(x => `<i class="${x.ok ? "on" : ""}"></i>`).join("");
  const n = items.filter(x => x.ok).length;
  $("lights").title = `연결 ${n}/${items.length} — ` + items.map(x => `${x.name} ${x.ok ? "●" : "○"}`).join(" · ") + " (눌러서 자세히)";
  $("lights").setAttribute("aria-label", `연결 ${items.length}개 중 ${n}개 됨`);
}
function connOpen(on) { if (on) $("connpop").style.left = Math.max(8, $("lights").getBoundingClientRect().left - 6) + "px"; $("connpop").hidden = !on; $("lights").setAttribute("aria-expanded", on); }
$("lights").onclick = () => connOpen($("connpop").hidden);
document.addEventListener("mousedown", e => { if (!$("connpop").hidden && !e.target.closest("#connpop,#lights")) connOpen(false); });
document.addEventListener("keydown", e => { if (e.key === "Escape" && !$("connpop").hidden) connOpen(false); });
/* 보고서 엔진 — 왼쪽 아래 '연결'에 보이고, 누르면 rhwp ↔ pyhwpx. rhwp 를 골랐는데 준비가 안 됐으면 한글로 물러선 것을 노랗게 */
function drawEngine() {
  const r = S.eng, fb = r.want !== r.engine;
  $("c-hwp").className = fb ? "w" : "";
  $("c-hwp-t").textContent = r.engine; drawLights();
  $("eng").title = `보고서 엔진 ${r.engine} — 눌러서 ${r.engine === "rhwp" ? "pyhwpx(이 PC 한글)" : "rhwp(한글 없이)"}로` + (fb ? `
rhwp 를 골랐지만 ${r.rhwp[1]} — 한글로 만듭니다` : "");
  $("eng").setAttribute("aria-label", `보고서 엔진 ${r.engine}, 눌러서 바꾸기`);
  draw();
}
async function loadEngine(v) {
  const r = await API.engine(v || "").catch(() => null);
  if (r) { S.eng = r; drawEngine(); }
  return r;
}
$("eng").onclick = async () => {
  const r = await loadEngine(S.eng.engine === "rhwp" ? "pyhwpx" : "rhwp");
  if (!r) return toast(`<b style="color:var(--bad)">엔진을 못 바꿨습니다</b>`, 5000);
  toast(r.want !== r.engine ? `<b style="color:var(--warn)">rhwp 를 못 씁니다</b> ${esc(r.rhwp[1])} — 이 PC 한글(pyhwpx)로 만듭니다`
    : r.engine === "rhwp" ? "<b>rhwp</b> 한글 없이 만듭니다 — 기상 · 일일 · 호우 대처상황과 서버판 보고서" : "<b>pyhwpx</b> 이 PC 한글로 만듭니다", 5000);
};
async function loadFiles() {
  const fs = await API.recent() || [];
  const ago = m => { const s = Date.now() / 1000 - m; return s < 3600 ? `${Math.max(1, Math.round(s / 60))}분 전` : s < 86400 ? `${Math.round(s / 3600)}시간 전` : `${Math.round(s / 86400)}일 전`; };
  const fi = e => e.startsWith("hwp") ? "h" : e === "gif" ? "g" : e === "html" ? "w" : "p";
  $("files").innerHTML = fs.slice(0, 20).map(f => `<div class="file" data-p="${esc(f.path)}" role="button" tabindex="0" title="${esc(f.name)} — 눌러서 열기"><span class="fi ${fi(f.ext)}">${esc(f.ext.toUpperCase().slice(0, 4))}</span><div><b>${esc(f.name)}</b><small>${ago(f.mtime)}</small></div><span class="o">↗</span></div>`).join("")
    || `<div class="empty">아직 만든 파일이 없습니다.</div>`;
}
/* 발표 시각 — 지금 나와 있는 자료의 발표 시각 · 다음 발표 시각(기상청 발표 기준, API 에 실리는 건 조금 뒤).
   단기 · 중기예보는 날씨누리 통보문(부산·울산·경남) PDF — 앱이 10분마다 받아 두고, 누르면 가장 최신 것을 연다(현재 = 그 PDF 의 발표 시각). 나머지는 날씨누리 그 화면 */
const WGO = "https://www.weather.go.kr";
const REL = [
  { n: "단기예보", hs: [5, 11, 17], m: 0, pdf: "day", page: "/w/forecast/notice.do?stnId=159", d: "예보 통보문(부산·울산·경남) PDF · 05 · 11 · 17시" },
  { n: "초단기예보", hs: [...Array(24).keys()], m: 30, url: WGO + "/w/forecast/overall/short-term.do", d: "매시 30분 · 앞으로 6시간 · API 는 +15분쯤" },
  { n: "날씨해설(통보문)", hs: [5, 11, 17], m: 0, url: WGO + "/w/forecast/commentary.do", d: "05 · 11 · 17시" },
  { n: "중기예보", hs: [18], m: 0, pdf: "week", page: "/w/forecast/overall/mid-term.do", d: "중기예보 통보문(부산·울산·경남) PDF · 18시(06시 발표 없음) · 4~10일 뒤" },
];
const hm = t => `${pad((t / 60 | 0) % 24)}:${pad(t % 60)}`;
function relTm(tm) {   // "YYYYMMDDHHMM" → 오늘이면 "HH:MM", 아니면 "D일 HH:MM"
  if (!tm) return "—";
  const d = new Date();
  return (+tm.slice(6, 8) === d.getDate() ? "" : `${+tm.slice(6, 8)}일 `) + `${tm.slice(8, 10)}:${tm.slice(10, 12)}`;
}
function tick() {
  if (!S.pinned && fromLocal($("dt").value) !== nowT()) { baseT(); if (Date.now() - (S.alAt || 0) > 600000) loadAlerts(); }   // 기준 칸도 시계를 따라 · 특보는 10분마다
  Promise.resolve().then(() => API.notice_info()).then(r => { if (r && JSON.stringify(r) !== JSON.stringify(S.notice)) { S.notice = r; drawRel(); } }).catch(() => {});
  drawRel();
}
function drawRel() {
  const d = new Date(), now = d.getHours() * 60 + d.getMinutes();
  $("rel").innerHTML = `<div class="rl relh"><span>발표 시각</span><span>현재</span><span>다음</span></div>` + REL.map(x => {
    const ts = x.hs.map(h => h * 60 + x.m), nx = ts.find(t => t > now) ?? ts[0] + 1440, cur = [...ts].reverse().find(t => t <= now) ?? ts[ts.length - 1];
    const c = x.pdf ? relTm(S.notice?.[x.pdf]) : hm(cur);
    return `<div class="rl"><a href="#" ${x.pdf ? `data-pdf="${x.pdf}" data-page="${x.page}" class="pdf"` : `data-url="${x.url}"`} title="${esc(x.d)} — ${x.pdf ? "최신 통보문 PDF 열기" : "날씨누리에서 보기"}">${esc(x.n)}</a><span>${c}</span><em>${hm(nx)}</em></div>`;
  }).join("");
}
$("rel").onclick = async e => {
  const p = e.target.closest("[data-pdf]");
  if (p) {
    e.preventDefault();
    toast("통보문 여는 중…", 1500);
    let r = null;
    try { r = await API.notice_open(p.dataset.pdf); } catch (_) {}
    const pg = WGO + p.dataset.page;
    if (r == null) return Promise.resolve(API.open_url(pg)).then(ok => { if (ok == null) window.open(pg, "_blank"); });
    if (r.tm) { S.notice = { ...(S.notice || {}), [p.dataset.pdf]: r.tm }; drawRel(); }
    if (!r.ok) toast(`<b style="color:var(--bad)">통보문을 못 열었습니다</b> ${esc(r.err || "")}`, 5000);
    return;
  }
  const b = e.target.closest("[data-url]"); if (!b) return; e.preventDefault(); Promise.resolve(API.open_url(b.dataset.url)).then(ok => { if (ok == null) window.open(b.dataset.url, "_blank"); });
};

/* 옵션 서랍 */
const EM_TAB = { combo: "combo", gif: "gif", rain: "em", forecast: "em" };
function openDr(k) {
  const r = S.all.find(x => x.key === k); if (!r) return;
  S.cur = r;
  $("dn").textContent = r.name; $("dd").textContent = r.desc; $("dth").innerHTML = thumb(r);
  $("dr").classList.toggle("wide", k === "meeting");   // 고를 문구가 많은 서랍 — 넓게(넣을 것 왼쪽 · 후보 오른쪽)
  $("tplm").hidden = true; $("dtpl").hidden = true;
  loadTpl(r);
  let h = "";
  if (window.MG?.has(k)) h = MG.html(r, fld)   // 완성본 견본이 있는 보고서 — 보고서 차례(구역)대로 + 오른쪽 견본 강조(report_guide.js)
    + (r.server ? `<div class="fs"><b>만드는 곳</b><div class="hint">서버판과 같은 엔진(server/jobs)으로 이 PC 에서 만들어 output 폴더에 둡니다.</div></div>` : "")
    + (r.tasks?.length ? `<div class="fs"><b>다른 작업</b><div class="tg">${r.tasks.map(t => `<span data-task="${esc(t.key)}">${esc(t.name)}</span>`).join("")}</div></div>` : "");
  else if (r.gui) h = `<div class="fs"><b>옵션</b><div class="hint">이 기능의 옵션 판을 불러오지 못했습니다.</div></div>`;
  else if (r.server || r.opts?.length) h = `<div class="fs"><b>옵션</b>${(r.opts || []).map(o => fld(o)).join("")}${CROPS[k] ? cropRow(CROPS[k]) : ""}</div>
    ${r.key === "meeting" ? `<div class="fs"><b>Ⅱ장 문구 — 중점 유의사항 · 조치계획</b><div class="hint">재난 종류로 거른 후보에서 고릅니다. 고른 문구는 눌러서 고칠 수 있고(○ 자리 채우기 · **…** 는 굵게), 이 PC 에 기억합니다.</div><div id="cm"></div></div>` : ""}
    ${r.server ? `<div class="fs"><b>만드는 곳</b><div class="hint">서버판과 같은 엔진(server/jobs)으로 이 PC 에서 만들어 output 폴더에 둡니다.</div></div>` : ""}`;   // 이 PC 에서 만드는 카드(Rust 판 기후재난 등)도 옵션은 보인다
  else h = `<div class="fs"><b>옵션</b><div class="hint">저장해 둔 설정으로 만듭니다.</div></div>`
    + (r.tasks?.length ? `<div class="fs"><b>다른 작업</b><div class="tg">${r.tasks.map(t => `<span data-task="${esc(t.key)}">${esc(t.name)}</span>`).join("")}</div></div>` : "");
  if (k === "typhoon_brief") h = `<div class="fs"><b>지금 태풍</b><div class="hint" id="tb-now">진행 중인 태풍을 묻는 중…</div></div>` + h
    + `<div class="fs"><b>샘플</b><div class="hint">가상 4기관 자료로 만든 브리핑 — 어떤 것인지 미리 봅니다(휴대폰 화면 · 진로 재생 · 경남 영향 시간).</div>
      <div style="display:flex;gap:6px;margin-top:6px"><button class="btn" id="tb-view">샘플 보기</button><button class="btn" id="tb-save">샘플 받기</button></div></div>`;
  $("db").innerHTML = h;
  fillDefaults(r);
  $("dgo").disabled = false;
  if (k === "typhoon_brief") tbCheck(r);
  if (k === "meeting") cmOpen();
  S.save = null; $("dsave").hidden = true;
  const [pk, tab0] = EM_TAB[k] ? ["emergency", EM_TAB[k]] : [k];   // 종합 · 움짤 · 실측 · 예측 카드 = 긴급보고서 옵션 판의 그 탭(같은 설정 파일)
  if (window.PANELS?.["opt_" + pk]) {                // 이 기능의 옵션 판(static/panels/opt_<키>.js) — 서랍 안에 그린다
    const box = document.createElement("div"); $("db").prepend(box);
    $("db").querySelectorAll(".fs").forEach(e => { if (/옵션/.test(e.querySelector("b")?.textContent || "")) e.remove(); });
    drawerPanel(pk, box, tab0).then(p => {
      if (S.cur === r && window.MG?.has(k)) MG.adopt(box.querySelector(".set-in"));   // 견본 구역마다 그 칸 카드(일일상황보고)
      if (S.cur === r && p?.save) { S.save = p.save; $("dsave").hidden = false; }
      if (S.cur === r && k === "nature") fillDefaults(r, ["title"]);   // 판(기간 · 이름 · 꼬리)이 그려진 뒤 제목을 그 값으로
    });
  }
  $("dgo").hidden = !!r.gui;
  document.querySelectorAll(".card").forEach(c => c.classList.toggle("sel", c.dataset.k === k));
  wxDoc(r); smpLoad(r);
  $("dr").classList.add("open"); document.querySelector(".body").classList.add("dr-on"); document.querySelector(".body").scrollTop = 0;
  ($("db").querySelector("input") || $("dgo")).focus?.();
}
/* 제목 · 기간 미리 채우기 — 보고서가 쓸 기본값 그대로(고칠 수 있다). 손으로 고친 칸은 다시 덮지 않는다(data-auto) */
async function fillDefaults(r, only) {
  // 상세기상전망 기준 시각 — 빈 칸 대신 그날 11:00(위 기준 일시를 손으로 바꿨으면 그 시각)을 채워 둔다. 날짜 · 시만 눌러 고친다(사용자 2026-12-14)
  if (r.key === "winter5" && !only) { const e = $("o-at"); if (e && !e.value) e.value = toLocal(S.pinned ? baseT() : baseT().slice(0, 8) + "1100"); }
  if (!(r.opts || []).some(o => ["title", "start", "end"].includes(o.k))) return;
  const kinds = [...document.querySelectorAll("#o-kinds .on")].map(x => x.dataset.v), typ = $("o-typ")?.value;
  const d12 = v => { const x = fromLocal(v || ""); return x.length >= 8 ? x.padEnd(12, "0").slice(0, 12) : ""; };   // 날짜 칸(YYYY-MM-DD)은 00:00 으로
  let se = only ? { start: d12($("o-start")?.value), end: d12($("o-end")?.value) } : {};   // 제목만 다시 — 고른 기간으로
  if (r.key === "nature") {                       // 호우 대처상황 보고 — 기간 · 재난 이름 · 꼬리는 옵션 판 칸(opt_nature.js)
    const pv = k => document.querySelector(`#db [data-k="nature_${k}"]`)?.value?.trim() || "";
    const d12 = v => { const x = v.replace(/\D/g, ""); return x.length >= 8 ? x.padEnd(12, "0").slice(0, 12) : ""; };
    se = { start: d12(pv("start")), end: d12(pv("end")), kind: pv("kind"), tail: pv("tail") };
  }
  const d = await Promise.resolve(API.defaults(r.key, baseT(), { kinds, typ, ...se })).catch(() => null);
  if (!d || S.cur !== r) return;
  for (const k of only || ["start", "end", "title"]) {
    const e = $(`o-${k}`), v = d[k];
    if (!e || !v || (e.value && !e.dataset.auto)) continue;
    e.value = e.type === "datetime-local" ? toLocal(v) : e.type === "date" ? toLocal(v).slice(0, 10) : v; e.dataset.auto = "1";
  }
}
document.addEventListener("input", e => { if (/^o-(title|start|end)$/.test(e.target.id)) delete e.target.dataset.auto; });
/* 날짜 칸 — 윈도(WebView2)는 오른쪽 아이콘을 눌러야 달력이 뜬다. 칸 어디를 눌러도 맥처럼 달력이 뜨게(사용자 2026-12-14) */
document.addEventListener("click", e => {
  const t = e.target;
  if (t instanceof HTMLInputElement && /^(date|datetime-local|time|month)$/.test(t.type) && !t.disabled && !t.readOnly) {
    try { t.showPicker?.(); } catch { }
  }
});
document.addEventListener("change", e => { if (S.cur && /^o-(start|end|typ)$/.test(e.target.id)) fillDefaults(S.cur, ["title"]); });
let natT = 0;   // 호우 대처상황 보고 — 판의 기간 · 이름 · 꼬리를 고치면 (손대지 않은) 제목도
document.addEventListener("input", e => { if (S.cur?.key === "nature" && /^nature_(start|end|kind|tail)$/.test(e.target.dataset?.k || "")) { clearTimeout(natT); natT = setTimeout(() => fillDefaults(S.cur, ["title"]), 400); } });
document.addEventListener("click", e => { if (S.cur?.key === "nature" && e.target.closest("#db [data-start]")) setTimeout(() => fillDefaults(S.cur, ["title"])); });
document.addEventListener("click", e => { if (S.cur && e.target.closest("#o-kinds span")) setTimeout(() => { kindTitle(); fillDefaults(S.cur, ["title"]); }); });
/* 재난 종류를 바꾸면 제목의 종류 낱말도 — 손으로 고친 제목이어도 「… 호우 대비」의 '호우' 자리만 갈아 끼운다(자동 제목은 fillDefaults 가 통째로) */
const KIND_W = "호우|태풍|강풍|풍랑|대설|한파|폭염";
function kindTitle() {
  const e = $("o-title"), ks = cmKinds();
  if (!e || !e.value.trim() || e.dataset.auto || !ks.length) return;
  const re = new RegExp(`(?:${KIND_W})(?:\\s*[·ㆍ,]\\s*(?:${KIND_W}))*`), k = ks.join("·");
  const v = re.test(e.value) ? e.value.replace(re, k) : /\s*대비/.test(e.value) ? e.value.replace(/\s*대비/, ` ${k} 대비`) : e.value;
  if (v !== e.value) { e.value = v; window.MG?.refresh(); }
}
/* 그림 범위 — 보고서마다 고정으로 들어가는 그림(풍수해 그림 셋 · 3시간 분포도 칸). 같은 종류는 어느 보고서든 같은 범위 */
const CROP_N = [["n_alert", "특보현황"], ["acc", "누적 강수량"], ["n_radar", "기상 레이더"]], CROP_D = ["dist3h", "3시간 분포도(QPF) 칸"];
window.CROPS = { nature: [...CROP_N, CROP_D], rainfc: [...CROP_N, CROP_D], meeting: [CROP_D], outlook: [CROP_D], snow: [CROP_D] };
window.cropRow = xs => `<div class="fld croprow"><label>그림 범위</label><div class="tg">${xs.map(([k, n]) => `<button class="btn sm" type="button" data-cropk="${esc(k)}" data-cropn="${esc(n)}" title="${esc(n)} — 끌어서 넣을 범위 고르기">${esc(n)}</button>`).join("")}</div>
  <div class="hint" style="grid-column:2">누르면 그 그림이 뜹니다 — 마우스로 끌어 넣을 범위를 네모로. 3시간 분포도는 한 칸에서 고르면 모든 칸에 같이.</div></div>`;
document.addEventListener("click", e => { const b = e.target.closest("[data-cropk]"); if (b) cropKind(b.dataset.cropk, b.dataset.cropn); });
/* 그림 칸 범위 — 고른 종류 그림을 받아 끌어서 네모. 0~1 비율로 main_prefs pic_box[종류] 에 둔다(같은 종류는 다 같이) */
function cropOpen(k) {
  const kind = $(`o-${k}`)?.querySelector(".on")?.dataset.v;
  if (!kind || kind === "none") { toast("넣을 그림을 먼저 고르세요", 3000); return; }
  cropKind(kind, $(`o-${k}`).querySelector(".on").textContent);
}
async function cropKind(kind, name) {
  const ov = document.createElement("div"); ov.className = "crop-ov";
  ov.innerHTML = `<div class="crop-box"><div class="crop-h"><b>${esc(name)} — 넣을 범위</b><small>끌어서 네모를 그리세요. 같은 종류 그림이면 어느 보고서 · 칸이든 이 범위를 씁니다.</small></div>
    <div class="crop-im"><div class="hint">그림 받는 중…</div></div>
    <div class="row"><button class="btn" data-c="all">전체(범위 없앰)</button><span style="flex:1"></span><button class="btn" data-c="x">닫기</button><button class="btn pri" data-c="ok" disabled>적용</button></div></div>`;
  document.body.append(ov);
  let box = null;
  const close = () => ov.remove();
  ov.addEventListener("click", async e => {
    const c = e.target.closest("[data-c]")?.dataset.c; if (!c) { if (e.target === ov) close(); return; }
    if (c === "x") return close();
    const r = await API.pic_box(kind, c === "all" ? null : box);
    if (r?.ok === false) { toast(`<b style="color:var(--bad)">저장 못 함</b> ${esc(r.err)}`, 5000); return; }
    toast(c === "all" ? `${esc(name)} — 그림 전체` : `${esc(name)} 범위 저장`, 2500); close();
  });
  const d = await API.slot_preview(kind, baseT()).catch(() => null);
  const wrap = ov.querySelector(".crop-im");
  if (!d?.img) { wrap.innerHTML = `<div class="hint">그림을 못 받았습니다.</div>`; return; }
  wrap.innerHTML = `<img src="${d.img}" alt="" draggable="false"><i class="sel" hidden></i>`;
  if (d.at) ov.querySelector(".crop-h small").textContent += ` 견본은 ${d.at} 에 받은 그림(보고서를 만들 때마다 새로).`;
  const im = wrap.querySelector("img"), sel = wrap.querySelector(".sel"), ok = ov.querySelector('[data-c="ok"]');
  const draw = () => { if (!box) { sel.hidden = true; return; } const [x0, y0, x1, y1] = box; Object.assign(sel.style, { left: x0 * 100 + "%", top: y0 * 100 + "%", width: (x1 - x0) * 100 + "%", height: (y1 - y0) * 100 + "%" }); sel.hidden = false; };
  box = d.box || null; draw(); ok.disabled = !box;
  const at = e => { const b = im.getBoundingClientRect(); return [Math.min(1, Math.max(0, (e.clientX - b.left) / b.width)), Math.min(1, Math.max(0, (e.clientY - b.top) / b.height))]; };
  wrap.addEventListener("pointerdown", e => {
    e.preventDefault(); wrap.setPointerCapture(e.pointerId); const p0 = at(e);
    const mv = ev => { const p = at(ev); box = [Math.min(p0[0], p[0]), Math.min(p0[1], p[1]), Math.max(p0[0], p[0]), Math.max(p0[1], p[1])]; draw(); ok.disabled = box[2] - box[0] < .05 || box[3] - box[1] < .05; };
    wrap.addEventListener("pointermove", mv);
    wrap.addEventListener("pointerup", () => wrap.removeEventListener("pointermove", mv), { once: true });
  });
}
document.addEventListener("click", e => { const b = e.target.closest("[data-crop]"); if (b && /^pic\d$/.test(b.dataset.crop) && S.cur) cropOpen(b.dataset.crop); });
function fld(o) {
  const id = `o-${o.k}`, hint = o.hint ? `<div class="hint" style="grid-column:2">${esc(o.hint)}</div>` : "";
  if (o.type === "multi") return `<div class="fld"><label>${esc(o.label)}</label><div class="tg" id="${id}">${o.values.map(v => `<span data-v="${esc(v)}" class="${(o.default || []).includes(v) ? "on" : ""}" role="checkbox" aria-checked="${(o.default || []).includes(v)}" tabindex="0">${esc(v)}</span>`).join("")}</div>${hint}</div>`;
  if (o.type === "choice") {   // 하나만 고른다 — values [[값, 글]]. 스방은 행망 밖(window.BJ false)이면 못 고르고 기본은 다음 것
    const off = v => v === "bangjae" && window.BJ === false;
    const def = off(o.default) ? (o.values.find(([v]) => !off(v)) || [""])[0] : (o.default ?? "");
    return `<div class="fld"><label>${esc(o.label)}</label><div class="tg one" id="${id}" role="radiogroup">${o.values.map(([v, t]) => off(v)
      ? `<span data-v="${esc(v)}" class="off" aria-disabled="true" title="행망(스방 서버)에 닿지 않습니다">${esc(t)}</span>`
      : `<span data-v="${esc(v)}" class="${v === def ? "on" : ""}" role="radio" aria-checked="${v === def}" tabindex="0">${esc(t)}</span>`).join("")}${/^pic\d$/.test(o.k) ? `<button class="btn" type="button" data-crop="${esc(o.k)}" title="고른 그림의 어느 부분을 넣을지 — 같은 종류 그림이면 어느 보고서 · 어느 칸이든 같이 쓴다">범위</button>` : ""}</div>${hint}</div>`;
  }
  const t = o.type === "int" ? "number" : o.type === "dt" ? "datetime-local" : o.type === "date" ? "date" : "text";
  return `<div class="fld"><label for="${id}">${esc(o.label)}</label><input type="${t}" id="${id}" ${o.type === "int" ? 'min="1" max="60"' : 'maxlength="60"'}>${hint}</div>`;
}
/* 상황판단회의 Ⅱ장 — 중점 유의사항 · 조치계획 문구 고르기(대시보드 작성 창과 같은 문구 파일 · 같은 자동 고르기).
   후보는 고른 재난 종류로 거르고(고른 것은 늘 보인다), 고른 문구는 글을 고칠 수 있다. 고른 것은 이 PC 에 기억(localStorage). */
const CM = [["유의사항", "중점유의사항", "중점 유의사항", 7], ["조치계획", "조치계획", "조치계획", 5]];   // [문구 묶음, 서식 칸, 제목, 자동 개수]
const cmKinds = () => [...document.querySelectorAll("#o-kinds .on")].map(x => x.dataset.v);
const cmBold = s => esc(s).replace(/\*\*(.+?)\*\*/g, "<b>$1</b>");
function cmPick(g, kinds, n) {                       // 종류마다 돌아가며 하나씩 — ○(채울 자리)가 있는 문구는 손으로 고를 때만
  const all = S.ph?.[g] || [], out = [];
  for (let round = 0; out.length < n && round < 20; round++) for (const k of kinds) {
    const p = all.find(x => (x.kinds || []).includes(k) && !out.includes(x) && !/○/.test(x.text));
    if (p && out.length < n) out.push(p);
  }
  return all.filter(x => out.includes(x)).map(p => ({ k: p.text, text: p.text, subs: [...(p.subs || [])] }));
}
function cmLoad() {
  let s = null; try { s = JSON.parse(localStorage.getItem("cm-sel") || "null"); } catch {}
  return s && s.유의사항 ? s : { 유의사항: cmPick("유의사항", cmKinds(), 7), 조치계획: cmPick("조치계획", cmKinds(), 5) };
}
function cmDraw() {
  if ($("cm-유의사항")) { cmDrawSplit(); window.MG?.refresh(); return; }   // 작성 도우미 — 묶음마다 제 구역에
  const box = $("cm"); if (!box) return;
  if (!S.ph) { box.innerHTML = `<div class="hint">문구 후보 읽는 중…</div>`; return; }
  if (S.ph.err) { box.innerHTML = `<div class="hint">문구 파일을 못 읽었습니다 — ${esc(S.ph.err)}</div>`; return; }
  box.innerHTML = CM.map(([g, , 제목]) => cmGroup(g, 제목, cmKinds())).join("") + `<div class="row"><button class="btn" id="cm-auto" type="button">종류대로 다시 고르기</button><button class="btn" id="cm-none" type="button">모두 빼기</button></div>`;
}
function cmGroup(g, 제목, kinds) {
  const sel = S.cm[g], keys = new Set(sel.map(x => x.k));
  const cand = (S.ph[g] || []).filter(p => !keys.has(p.text) && (!kinds.length || (p.kinds || []).some(k => kinds.includes(k))));
  return `<div class="cmg"><div class="cmh"><b>${제목}</b><small>${sel.length}개 넣음 · 후보 ${cand.length}개</small></div>
      <div class="cm2">
        <div class="cmc" aria-label="${제목} — 넣을 문구"><div class="cmch">넣을 문구 <small>체크를 풀면 뺍니다 · 글을 고칠 수 있습니다</small></div>
          ${sel.map((x, i) => `<div class="cmr on"><input type="checkbox" checked data-cmx="${g}:${i}" aria-label="빼기"><div><input class="cmt" data-cme="${g}:${i}" value="${esc(x.text)}" aria-label="${제목} 문구 고치기">${x.subs.length ? `<small>${x.subs.map(esc).join(" · ")}</small>` : ""}</div></div>`).join("") || `<div class="hint cme">오른쪽 후보를 눌러 넣으세요.</div>`}</div>
        <div class="cmc" aria-label="${제목} — 후보"><div class="cmch">후보 <small>눌러서 넣기</small><button class="btn sm cmed" type="button" data-cmedit="${g}" title="${제목} 후보 목록 고치기 — 문구 추가 · 고치기 · 지우기 · 재난 종류">편집</button></div>
          ${cand.map(p => `<label class="cmr"><input type="checkbox" data-cmp="${g}:${esc(p.text)}"><span>${cmBold(p.text)}${/○/.test(p.text) ? ' <em class="cmo">○ 채우기</em>' : ""}</span></label>`).join("") || `<div class="hint cme">${sel.length ? "남은 후보가 없습니다." : "고른 재난 종류에 맞는 문구가 없습니다."}</div>`}</div>
      </div></div>`;
}
function cmDrawSplit() {
  for (const [g, , 제목] of CM) {
    const box = $("cm-" + g); if (!box) continue;
    box.innerHTML = !S.ph ? `<div class="hint">문구 후보 읽는 중…</div>` : S.ph.err ? `<div class="hint">문구 파일을 못 읽었습니다 — ${esc(S.ph.err)}</div>`
      : !S.cm ? "" : cmGroup(g, 제목, cmKinds());
  }
}
const cmSave = () => { try { localStorage.setItem("cm-sel", JSON.stringify(S.cm)); } catch {} };
async function cmOpen() {
  S.cm = null;
  if (!S.ph || S.ph.err) { S.ph = null; cmDraw(); try { S.ph0 = await API.phrases(); S.ph = cmMine(S.ph0); } catch (e) { S.ph = { err: e.message || String(e) }; } }
  S.cm = cmLoad(); cmDraw();
}
/* 후보 목록 고치기 — [편집] 창. 고친 목록은 이 PC(브라우저)에 묶음째 둔다(cm-ph). 원래대로 = 문구 파일 것 */
const CM_KINDS = ["호우", "태풍", "강풍", "풍랑", "대설", "한파", "폭염"];
const cmMineGet = () => { try { return JSON.parse(localStorage.getItem("cm-ph") || "{}") || {}; } catch { return {}; } };
const cmMine = ph => { const m = cmMineGet(), o = { ...ph }; for (const g of ["유의사항", "조치계획"]) if (Array.isArray(m[g])) o[g] = m[g]; return o; };
function cmEdit(g) {
  const 제목 = CM.find(x => x[0] === g)?.[2] || g;
  let xs = (S.ph?.[g] || []).map(p => ({ text: p.text, kinds: [...(p.kinds || [])], subs: [...(p.subs || [])], src: p.src || "" }));
  const ov = document.createElement("div"); ov.className = "crop-ov cmedov";
  const row = (p, i) => `<div class="cmer" data-i="${i}"><div class="cmer1"><textarea rows="2" data-f="text" aria-label="문구" placeholder="문구 — **굵게** · ○ 채울 자리">${esc(p.text)}</textarea>
      <button class="ic" type="button" data-del title="이 문구 지우기" aria-label="지우기"><svg viewBox="0 0 24 24"><path d="M6 6l12 12M18 6 6 18"/></svg></button></div>
    <div class="tg cmek">${CM_KINDS.map(k => `<span data-k="${k}" class="${p.kinds.includes(k) ? "on" : ""}" role="checkbox" aria-checked="${p.kinds.includes(k)}" tabindex="0">${k}</span>`).join("")}</div>
    <textarea rows="1" data-f="subs" class="cmes" aria-label="세부 줄" placeholder="세부 줄(- … · ※ …) — 한 줄에 하나">${esc(p.subs.join("\n"))}</textarea></div>`;
  const draw = () => { ov.querySelector(".cmel").innerHTML = xs.map(row).join("") || `<div class="hint">문구가 없습니다 — [+ 문구 추가]</div>`; ov.querySelector(".cmen").textContent = `${xs.length}개`; };
  ov.innerHTML = `<div class="crop-box cmebox" role="dialog" aria-label="${esc(제목)} 후보 편집"><div class="crop-h"><b>${esc(제목)} — 후보 목록 편집 <small class="cmen"></small></b>
      <small>문구를 고치고 · 지우고 · 더합니다. 재난 종류를 눌러 어느 종류일 때 후보로 보일지 고릅니다. 이 ${document.documentElement.classList.contains("web") ? "브라우저" : "PC"} 에 기억합니다.</small></div>
    <div class="cmel"></div>
    <div class="row"><button class="btn" data-c="add">+ 문구 추가</button><button class="btn" data-c="reset" title="문구 파일(template/상황판단회의_문구.json) 목록으로">원래대로</button><span style="flex:1"></span><button class="btn" data-c="x">닫기</button><button class="btn pri" data-c="ok">저장</button></div></div>`;
  document.body.append(ov); draw();
  const close = () => { ov.remove(); document.removeEventListener("keydown", esck, true); };
  const esck = e => { if (e.key === "Escape") { e.stopPropagation(); close(); } };
  document.addEventListener("keydown", esck, true);
  ov.addEventListener("input", e => {
    const r = e.target.closest(".cmer"), f = e.target.dataset.f; if (!r || !f) return;
    const p = xs[+r.dataset.i]; if (f === "text") p.text = e.target.value; else p.subs = e.target.value.split("\n").map(s => s.trim()).filter(Boolean);
  });
  ov.addEventListener("click", e => {
    const r = e.target.closest(".cmer");
    const k = e.target.closest(".cmek span");
    if (k && r) { const p = xs[+r.dataset.i], v = k.dataset.k; p.kinds = p.kinds.includes(v) ? p.kinds.filter(x => x !== v) : [...p.kinds, v]; k.classList.toggle("on"); k.setAttribute("aria-checked", String(k.classList.contains("on"))); return; }
    if (e.target.closest("[data-del]") && r) { xs.splice(+r.dataset.i, 1); draw(); return; }
    const c = e.target.closest("[data-c]")?.dataset.c; if (!c) { if (e.target === ov) close(); return; }
    if (c === "x") return close();
    if (c === "add") { xs.unshift({ text: "", kinds: cmKinds().slice(0, 1), subs: [], src: "" }); draw(); ov.querySelector(".cmel textarea")?.focus(); return; }
    if (c === "reset") { xs = (S.ph0?.[g] || []).map(p => ({ text: p.text, kinds: [...(p.kinds || [])], subs: [...(p.subs || [])], src: p.src || "" })); draw(); toast("문구 파일 목록으로 — [저장]을 눌러야 바뀝니다", 3000); return; }
    if (c === "ok") {
      const out = xs.map(p => ({ ...p, text: p.text.trim() })).filter(p => p.text);
      const m = cmMineGet();
      if (JSON.stringify(out) === JSON.stringify(S.ph0?.[g] || [])) delete m[g]; else m[g] = out;   // 파일 것과 같으면 내 목록을 지운다(파일이 바뀌면 따라가게)
      try { localStorage.setItem("cm-ph", JSON.stringify(m)); } catch {}
      S.ph = { ...S.ph, [g]: out }; cmDraw(); close(); toast(`${esc(제목)} 후보 ${out.length}개 저장`, 2500);
    }
  });
  ov.addEventListener("keydown", e => { const k = e.target.closest?.(".cmek span"); if (k && (e.key === "Enter" || e.key === " ")) { e.preventDefault(); k.click(); } });
}
document.addEventListener("click", e => { const b = e.target.closest("[data-cmedit]"); if (b && S.ph && !S.ph.err) { e.stopPropagation(); cmEdit(b.dataset.cmedit); } }, true);
document.addEventListener("change", e => {
  const t = e.target;
  if (t.dataset.cmx) { const [g, i] = t.dataset.cmx.split(":"); S.cm[g].splice(+i, 1); cmSave(); cmDraw(); }
  else if (t.dataset.cmp) { const [g, ...k] = t.dataset.cmp.split(":"), p = (S.ph[g] || []).find(x => x.text === k.join(":")); if (p) S.cm[g].push({ k: p.text, text: p.text, subs: [...(p.subs || [])] }); cmSave(); cmDraw(); }
});
document.addEventListener("input", e => { const t = e.target; if (t.dataset.cme) { const [g, i] = t.dataset.cme.split(":"); S.cm[g][+i].text = t.value; cmSave(); } });
document.addEventListener("click", e => {
  if (e.target.id === "cm-auto") { S.cm = { 유의사항: cmPick("유의사항", cmKinds(), 7), 조치계획: cmPick("조치계획", cmKinds(), 5) }; cmSave(); cmDraw(); }
  else if (e.target.id === "cm-none") { S.cm = { 유의사항: [], 조치계획: [] }; cmSave(); cmDraw(); }
  else if (e.target.closest("#o-kinds span")) setTimeout(cmDraw);     // 종류를 바꾸면 후보만 다시(고른 것은 그대로)
});
function readOpts(r) {
  const out = {};
  for (const o of r.opts || []) {
    const e = $(`o-${o.k}`); if (!e) continue;
    if (o.type === "multi") out[o.k] = [...e.querySelectorAll(".on")].map(x => x.dataset.v);
    else if (o.type === "choice") { const v = e.querySelector(".on")?.dataset.v; if (v) out[o.k] = v; }
    else if (e.value) out[o.k] = o.type === "dt" ? fromLocal(e.value) : e.value;
  }
  if (r.key === "meeting" && S.cm) for (const [g, 칸] of CM) out[칸] = S.cm[g].filter(x => x.text.trim()).map(x => ({ text: x.text.trim(), subs: x.subs }));
  return out;
}
/* 실제 사례 샘플 — 만들기 단추 밑 한 줄. 지난 한파 · 대설 · 호우 때 받아 둔 자료(녹화)로 그때 보고서를 바로(녹화는 처음 누를 때 클라우드에서) */
function smpLoad(r) {
  $("dsmp").hidden = true; $("dsmp").innerHTML = "";
  if (!r) return;
  Promise.resolve().then(() => API.samples(r.key)).then(xs => {
    if (S.cur !== r || !xs?.length) return;
    $("dsmp").innerHTML = `<span>실제 사례로</span>` + xs.map(x => `<button class="btn sm" data-smp="${esc(x.file)}" data-args='${esc(JSON.stringify(x.args || {}))}' title="${esc(x.label)} — 그때 받아 둔 자료로 만듭니다(처음 한 번만 자료를 받고, 기상청에는 묻지 않음)"><svg viewBox="0 0 24 24"><path d="m6 4 14 8-14 8z"/></svg>${esc(x.short || x.label)}</button>`).join("");
    $("dsmp").hidden = false;
  }).catch(() => {});
}
$("dsmp").onclick = e => {
  const b = e.target.closest("[data-smp]"); if (!b || !S.cur) return;
  let a = {}; try { a = JSON.parse(b.dataset.args || "{}"); } catch {}
  API.run(S.cur.key, "", baseT(), { ...a, _sample: b.dataset.smp });
  toast(`<b>샘플</b> ${esc(b.textContent)} 로 만듭니다`, 2500);
};
/* 보고서를 고르면 오른쪽 칸(경남 지도 자리)에 그 보고서 견본을 크게 — 아래 #wxguide 는 보고서별 작성 가이드 자리(아직 비어 있음) */
function wxDoc(r) {
  const mg = !!r && !!window.MG?.has(r.key);               // 완성본 견본 — 쪽을 다 펼치고 구역 강조(report_guide.js)
  window.MG?.show(mg, r?.key);
  const on = !!r && REAL.has(r.key) && !mg;
  document.querySelector(".wx").classList.toggle("mg", mg);
  document.querySelector(".wx").classList.toggle("doc", on || mg);
  $("wxdoc").hidden = !on;
  if (on) { $("wxdoc-img").src = `thumbs/${r.key}.${r.key === "gif" ? "gif" : "jpg"}`; $("wxdoc-img").alt = `${r.name} 견본`; }
}
function closeDr() { wxDoc(null); $("tplm").hidden = true; $("dr").classList.remove("open"); document.querySelector(".body").classList.remove("dr-on"); document.querySelectorAll(".card.sel").forEach(c => c.classList.remove("sel")); S.cur = null; }

/* 여러 개 고르기 → [모두 만들기] — 카드의 ✓ 단추(또는 Ctrl/⌘ + 카드 누르기). 기본 옵션으로 차례대로 맡기고,
   몇 개를 같이 만들지는 설정 › 자료 받는 곳 '동시에 만들기'(넘는 것은 진행 칸에 '대기') */
document.head.insertAdjacentHTML("beforeend", `<style>.card .pk{opacity:.45;border:1px solid var(--line2);background:transparent;border-radius:6px;width:26px;height:26px;display:grid;place-items:center;cursor:pointer;margin-right:4px}
.card .pk svg{width:14px;height:14px;fill:none;stroke:currentColor;stroke-width:2.4}.card:hover .pk,.card .pk.on{opacity:1}.card .pk.on{background:var(--acc);color:#fff;border-color:var(--acc)}
.card.picked{outline:2px solid var(--acc);outline-offset:-2px}#pickbar{position:fixed;left:50%;bottom:18px;transform:translateX(-50%);z-index:60;display:flex;gap:8px;align-items:center;padding:8px 12px;border-radius:12px;background:var(--panel);border:1px solid var(--line2);box-shadow:0 6px 24px #0006;font-size:13px}</style>`);
function pickToggle(k) {
  if (S.pick.has(k)) S.pick.delete(k); else S.pick.add(k);
  draw(); drawPick();
}
function drawPick() {
  let b = $("pickbar");
  if (!S.pick.size) { if (b) b.remove(); return; }
  if (!b) { b = document.createElement("div"); b.id = "pickbar"; b.setAttribute("role", "region"); b.setAttribute("aria-label", "고른 보고서"); document.body.appendChild(b); }
  const names = [...S.pick].map(k => S.all.find(r => r.key === k)?.name || k);
  b.innerHTML = `<span title="${esc(names.join(" · "))}"><b>${S.pick.size}개</b> 고름</span><button class="btn pri" id="pick-go">모두 만들기</button><button class="btn" id="pick-x">풀기</button>`;
}
async function makePicked() {
  const keys = S.all.filter(r => S.pick.has(r.key) && !r.gui).map(r => r.key);   // 화면 차례대로
  S.pick.clear(); draw(); drawPick();
  for (const k of keys) await make(k);
  toast(`<b>${keys.length}개</b> 맡김 — 동시에 만드는 수는 설정 › 자료 받는 곳 '동시에 만들기'`, 4000);
}

/* 일일상황보고 원자료 고르기 — 1쪽 경남소방 사건 · 사고 · 2쪽 행안부 일일상황 항목을 한 창에서(왼쪽 고르기 · 오른쪽 미리보기, PC 앱 2026-12 사용자).
   그날 파일은 지난번 폴더 · 받은자료 · 내려받기 · 바탕화면 · 문서에서 찾고, 없으면 홈페이지(경남소방 게시판 · 행안부 안전관리일일상황)에서 받는다
   — 두 곳 다 그날 06시 조금 넘어 올라온다. 행망 PC 는 보고서 서버가 대신 받는다.
   고른 것은 옵션(p1_fire · p1_pick · p2_mois · p2_pick_b · p2_pick_a)에 저장 — 그날 이미 골랐으면 [만들기]는 다시 묻지 않는다(옵션 › 2쪽 [고르기 · 미리보기]로 다시).
   고르지 않고 만들면(예약 작업 등) 보고서 만드는 쪽이 그날 파일을 찾거나 받아 처음 고르기로 넣는다(app/src/local.rs). 취소하면 false */
document.head.insertAdjacentHTML("beforeend", `<style>.p2i{display:flex;gap:10px;align-items:flex-start;padding:7px 10px;border:1px solid var(--line2);border-radius:9px;cursor:pointer;background:var(--panel2)}
.p2i:has(input:checked){border-color:var(--acc)}.p2i input{margin-top:3px;width:16px;height:16px;flex:none}.p2i small{display:block;color:var(--ink3);margin-top:2px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;max-width:520px}
.ddlg.drop{outline:2px dashed var(--acc);outline-offset:-6px}.ddlg h4{margin:10px 0 4px;font-size:14px}.ddlg .dp img{display:block;width:100%;background:#fff;margin:0 0 10px;box-shadow:0 2px 10px #0004}
.ddlg .dp{overflow:auto;background:var(--panel2);border:1px solid var(--line2);border-radius:10px;padding:10px;position:relative;min-height:0}.ddlg .dpst{position:sticky;top:0;z-index:2;font-size:12px;padding:4px 8px;border-radius:8px;background:var(--panel);display:inline-block;margin-bottom:6px}
.ddlg section{padding:2px 0 10px;border-bottom:1px solid var(--line2)}.ddlg section:last-child{border-bottom:0}.ddlg .crop-h small{font-size:12px}
.ddlg .dwxo>summary{list-style:none;cursor:pointer;display:flex;align-items:center;gap:8px;margin-top:10px;padding:8px 12px;border:1px solid var(--line2);border-radius:9px;background:var(--panel2);font-size:13px;font-weight:600;color:var(--ink)}
.ddlg .dwxo>summary::-webkit-details-marker{display:none}.ddlg .dwxo>summary::before{content:"▸";color:var(--acc);transition:transform .15s}.ddlg .dwxo[open]>summary::before{transform:rotate(90deg)}
.ddlg .dwxo>summary:hover{border-color:var(--acc)}.ddlg .dwxo>summary small{font-weight:400;color:var(--ink3)}.ddlg .dwxo[open]>summary{border-color:var(--acc)}
.ddlg .dwxbox{margin-top:8px}.ddlg .dwxbox .card2>h3>small{display:none}</style>`);
/* 웹(서버판) — 원자료 파일 올리기(조각 base64 · server/src/dailyweb.rs 원자료올리기) → {path, name} */
async function upDaily(k, ymd, file) {
  const b = new Uint8Array(await file.arrayBuffer()), CH = 1_500_000, n = Math.max(1, Math.ceil(b.length / CH));
  let r;
  for (let i = 0; i < n; i++) {
    const part = b.subarray(i * CH, (i + 1) * CH);
    let bin = ""; for (let j = 0; j < part.length; j += 0x8000) bin += String.fromCharCode.apply(null, part.subarray(j, j + 0x8000));
    r = await API.p("opt_daily", "원자료올리기", [k, ymd, i, n, btoa(bin), file.name]);
    if (!r?.ok) throw new Error(r?.err || "올리기 실패");
  }
  return r.v;
}
const pickLocal = () => new Promise(res => { const i = document.createElement("input"); i.type = "file"; i.accept = ".hwp,.hwpx"; i.onchange = () => res(i.files?.[0] || null); i.click(); });
const srcOfName = n => /소방/.test(n) ? "fire" : "mois";

/* 웹(서버판) [만들기] 앞 — 「소방 · 행안부 일일상황이 올라왔는지 확인하고 만들까요?」(사용자 2026-12-13).
   [확인하고 만들기] → 1분마다 서버가 그날 것을 받아 본다(원자료). 하나라도 나오면 [고르기]가 켜지고, 다 나오면 바로 고르기 창으로.
   파일을 손으로 올려도 된다. → "pick"(고르기 창으로) · "now"(바로 만들기) · false(취소) */
async function dailyWait() {
  const P = (fn, ...a) => API.p("opt_daily", fn, a).then(r => { if (!r?.ok) throw new Error(r?.err || "실패"); return r.v; });
  let v = {}; try { v = (await P("읽기"))?.v || {}; } catch { }
  const t = dailyT(), ymd = t.slice(0, 8), M = +t.slice(4, 6), D = +t.slice(6, 8), 날 = `${M}. ${D}.`, p2on = true;   // 2쪽은 늘(옵션 없앰 2026-12-14)
  const need = p2on ? ["fire", "mois"] : ["fire"], 이름 = { fire: "소방 — 소방활동 일일상황보고", mois: "행안부 — 국민 안전관리 일일상황" };
  return new Promise(done => {
    const ov = document.createElement("div"); ov.className = "crop-ov";
    ov.innerHTML = `<div class="crop-box dwait" role="dialog" aria-label="일일상황보고 원자료 확인" style="width:min(620px,94vw)">
      <div class="crop-h"><b>일일상황보고 (${esc(날)}) — 소방 · 행안부 일일상황</b><small>두 곳 다 보통 06시 조금 넘어 게시판에 올라옵니다.</small></div>
      <div class="dw1"><p style="margin:4px 0 10px">소방 · 행안부 일일상황이 올라왔는지 확인하고 만들까요?</p>
        <div class="hint" style="font-size:12px">확인하면 1분마다 게시판을 보고, 하나라도 올라오면 고르기 창으로 갈 수 있습니다. 파일이 있으면 직접 올려도 됩니다.</div></div>
      <div class="dw2" hidden style="display:grid;gap:8px">${need.map(k => `<div class="row p2i" data-w="${k}" style="cursor:default"><span style="flex:1;min-width:0"><b>${esc(이름[k])}</b><small class="dws">확인 중…</small></span><button class="btn sm" data-q="up" data-s="${k}">파일 올리기</button></div>`).join("")}
        <div class="row"><small class="hint dwn"></small><span style="flex:1"></span><button class="btn sm" data-q="now2">지금 확인</button></div></div>
      <div class="row"><span style="flex:1"></span><button class="btn" data-q="x">취소</button><button class="btn" data-q="now" title="기다리지 않고 받아 둔 것으로(없으면 1쪽 견본 · 2쪽 지움)">바로 만들기</button><button class="btn pri" data-q="ok">확인하고 만들기</button></div></div>`;
    document.body.append(ov);
    const $q = s => ov.querySelector(s), st = {}, okBtn = $q('[data-q="ok"]');
    let next = 0, tick = 0, busy = false, step = 1;
    const close = r => { clearInterval(tick); document.removeEventListener("keydown", esck, true); ov.remove(); done(r); };
    const esck = e => { if (e.key === "Escape") { e.stopPropagation(); close(false); } };
    document.addEventListener("keydown", esck, true);
    const draw = () => {
      for (const k of need) {
        const row = $q(`[data-w="${k}"]`), s = st[k];
        row.querySelector(".dws").innerHTML = !s ? "확인 중…" : s.ok ? `✅ ${esc(s.name || "")}` : `⏳ ${esc(s.wait || "아직 없습니다")}`;
        row.style.borderColor = s?.ok ? "var(--acc)" : "";
      }
      const n = need.filter(k => st[k]?.ok).length;
      okBtn.disabled = !n; okBtn.textContent = n === need.length ? "고르기" : n ? `나온 것으로 고르기 (${n}/${need.length})` : "기다리는 중…";
    };
    const check = async () => {
      if (busy) return; busy = true; $q(".dwn").textContent = "게시판 보는 중…";
      try { const r = await P("원자료", ymd, p2on); for (const k of need) st[k] = r[k] || st[k]; } catch (e) { $q(".dwn").textContent = "⚠ " + (e?.message || e); }
      busy = false; next = Date.now() + 60_000; draw();
      if (need.every(k => st[k]?.ok)) close("pick");   // 다 나왔다 — 고르기 창으로
    };
    const go2 = () => {
      step = 2; $q(".dw1").hidden = true; $q(".dw2").hidden = false; $q('[data-q="now"]').textContent = "바로 만들기";
      draw(); check();
      tick = setInterval(() => {
        if (busy) return;
        const s = Math.max(0, Math.round((next - Date.now()) / 1000));
        $q(".dwn").textContent = `다음 확인 ${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")} — 1분마다`;
        if (s <= 0) check();
      }, 1000);
    };
    ov.addEventListener("click", async e => {
      const b = e.target.closest("[data-q]"), q = b?.dataset.q; if (!q) return;
      if (q === "x") return close(false);
      if (q === "now") return close("now");
      if (q === "now2") return check();
      if (q === "ok") { if (step === 1) return go2(); return close("pick"); }
      if (q === "up") {
        const k = b.dataset.s, f = await pickLocal(); if (!f) return;
        b.disabled = true; b.textContent = "올리는 중…";
        try { const r = await upDaily(k, ymd, f); st[k] = { ok: true, name: r.name, path: r.path }; }
        catch (er) { toast(`<b style="color:var(--bad)">올리기 못 함</b> ${esc(er?.message || er)}`, 6000); }
        b.disabled = false; b.textContent = "파일 올리기"; draw();
        if (need.every(k2 => st[k2]?.ok)) close("pick");
      }
    });
    // 끌어다 놓기 — 이름에 '소방'이 있으면 소방, 아니면 행안부
    ov.addEventListener("dragover", e => { e.preventDefault(); });
    ov.addEventListener("drop", async e => {
      e.preventDefault(); if (step === 1) go2();
      for (const f of [...(e.dataTransfer?.files || [])].filter(f => /\.hwpx?$/i.test(f.name))) {
        const k = srcOfName(f.name); if (!need.includes(k)) continue;
        try { const r = await upDaily(k, ymd, f); st[k] = { ok: true, name: r.name, path: r.path }; } catch (er) { toast(`<b style="color:var(--bad)">올리기 못 함</b> ${esc(er?.message || er)}`, 6000); }
      }
      draw(); if (need.every(k => st[k]?.ok)) close("pick");
    });
  });
}

/* 일일상황보고 강수량 줄 고르기(사용자 2026-12-13) — N일간 · 없음 */
const RAIN_OPT = (cur, first) => (first ? [["1", "1일"], ["2", "2일간"], ["3", "3일간"], ["5", "5일간"], ["7", "7일간"], ["0", "없음"]]
  : [["0", "없음"], ["1", "1일"], ["2", "2일간"], ["3", "3일간"], ["5", "5일간"], ["7", "7일간"]])
  .map(([k, t]) => `<option value="${k}"${String(cur) === k ? " selected" : ""}>${t}</option>`).join("");
// SVG의 한 줄은 여러 글자 조각으로 나뉜다. 같은 높이의 글을 모아 바뀐 첫 줄을 표시한다.
function markEditedLine(page, before, after) {
  if (!before || page.hidden || before === after) return;
  const rows = svg => {
    const root = new DOMParser().parseFromString(svg, "image/svg+xml").documentElement;
    const height = root.viewBox?.baseVal.height || parseFloat(root.getAttribute("height"));
    const text = new Map();
    root.querySelectorAll("text[y]").forEach(t => {
      const y = Math.round(parseFloat(t.getAttribute("y")));
      if (y > 0 && y <= height) text.set(y, (text.get(y) || "") + t.textContent);
    });
    return { height, text };
  };
  const old = rows(before), next = rows(after);
  const y = [...next.text.keys()].sort((a,b) => a-b).find(y => next.text.get(y) !== old.text.get(y));
  if (!y) return;
  page.querySelector(".rv-line")?.remove();
  const line = document.createElement("div");
  line.className = "rv-line";
  line.style.top = Math.max(0, y / next.height * 100) + "%";
  page.append(line);
  const sc = page.closest(".dp"), rect = line.getBoundingClientRect(), bounds = sc.getBoundingClientRect();
  if (rect.top < bounds.top || rect.bottom > bounds.bottom) {
    sc.scrollTop += rect.top - bounds.top - sc.clientHeight / 3;
  }
  setTimeout(() => line.remove(), 2200);
}

// PC 실시간 창 공통. 입력 직후부터 그림의 디코딩이 끝날 때까지 이전 검토본을 내보내지 않는다.
function liveReview(ov, retry, { advisory = false, sourceWarnings = () => [] } = {}) {
  const box = ov.querySelector(".dv3"), pane = box.querySelector(".dr"), sc = pane.querySelector(".dp");
  const doc = sc.querySelector(".dpp"), ok = pane.querySelector('[data-q="ok"]');
  box.classList.add("reviewing");
  pane.insertAdjacentHTML("afterbegin", `<div class="rv-tools">
    <button type="button" aria-label="축소">−</button><button type="button" title="너비에 맞추기">폭 맞춤</button><button type="button" aria-label="확대">＋</button>
    <button type="button" class="rv-state" aria-live="polite"></button></div>
    <div class="rv-divider" role="separator" aria-orientation="vertical" aria-label="설정 영역 너비" tabindex="0"></div>`);
  const [minus, fit, plus, status] = pane.querySelectorAll(".rv-tools button");
  const grip = pane.querySelector(".rv-divider");
  function split(px) {
    const size = Math.round(Math.min(box.clientWidth - 390, Math.max(440, px)));
    box.style.setProperty("--left-width", size + "px");
    grip.setAttribute("aria-valuenow", size);
  }
  grip.setAttribute("aria-valuemin", 440);
  grip.setAttribute("aria-valuemax", box.clientWidth - 390);
  grip.setAttribute("aria-valuenow", pane.offsetLeft);
  grip.onpointerdown = e => grip.setPointerCapture(e.pointerId);
  grip.onpointermove = e => { if (grip.hasPointerCapture(e.pointerId)) split(e.clientX - box.getBoundingClientRect().left); };
  grip.onkeydown = e => {
    if (!["ArrowLeft","ArrowRight"].includes(e.key)) return;
    e.preventDefault();
    split(pane.offsetLeft + (e.key === "ArrowLeft" ? -20 : 20));
  };
  let zoom = 100;
  function scale(n) {
    const old = zoom;
    zoom = Math.min(250, Math.max(75, n));
    const x = sc.scrollLeft + sc.clientWidth / 2, y = sc.scrollTop + sc.clientHeight / 2;
    doc.style.width = zoom + "%";
    fit.textContent = zoom === 100 ? "폭 맞춤" : zoom + "%";
    minus.disabled = zoom === 75; plus.disabled = zoom === 250;
    sc.scrollLeft = x * zoom / old - sc.clientWidth / 2;
    sc.scrollTop = y * zoom / old - sc.clientHeight / 2;
  }
  minus.onclick = () => scale(zoom - 25); plus.onclick = () => scale(zoom + 25); fit.onclick = () => scale(100);
  sc.addEventListener("wheel", e => {
    if (!e.ctrlKey) return;
    e.preventDefault(); scale(zoom + (e.deltaY < 0 ? 25 : -25));
  }, { passive: false });

  let version = 0, pending = 0, saving = false, current = null, error = "";
  function update() {
    if (!advisory) ok.disabled = !current || !!pending || saving;
    const ready = current && !pending;
    const label = ready ? current.label : pending ? "자료 처리 중…" : "반영 중…";
    status.textContent = error ? "실패 · 다시 시도" : saving ? "저장 중…" : label;
    status.title = error || (ready ? "검토 내용 보기" : label);
    status.disabled = saving || (!ready && !error);
    status.classList.toggle("warn", !!error || !!current?.warnings.length);
    pane.setAttribute("aria-busy", String(!error && (!ready || saving)));
  }
  update();
  async function inspect(item, submit) {
    const warnings = item.warnings.map(w => `<p class="rv-warning">${esc(w)}</p>`).join("");
    const body = `<div class="rv-check">${warnings}${item.changes.length ? changeTable(item.changes) : ""}</div>` +
      (advisory ? "<p>만들기를 누른 시점의 선택으로 새로 생성합니다.</p>" : "<p>검토한 자료 그대로 저장합니다. 한글에서 최종 쪽 나눔을 확인하세요.</p>");
    return await askBox("만들기 전 검토", body, submit ? [["back","돌아가기"],["save","확인 후 만들기",1]] : [["back","닫기",1]], true) === "save";
  }
  status.onclick = () => error ? retry() : current && inspect(current, false);
  return {
    start() {
      current = null; error = ""; pane.querySelector(".rv-error")?.remove(); update();
      return ++version;
    },
    async wait(promise) {
      pending++; update();
      try { return await promise; } finally { pending--; update(); }
    },
    valid: id => id === version && ov.isConnected,
    async finish(id, r, err) {
      if (!this.valid(id)) return;
      try {
        if (err) throw err;
        if (!r?.snapshot || !r.tm || !(r.pages?.length || r.png)) throw Error("검토할 결과가 없습니다");
        const images = [...doc.querySelectorAll("img")];
        if (!images.length) throw Error("문서를 표시하지 못했습니다");
        await Promise.all(images.map(m => m.decode()));
        if (!this.valid(id)) return;
        const changes = r.changes || [];
        const warnings = [...sourceWarnings(), ...(r.log || []).filter(s => /^[⚠📢]/u.test(s))];
        if (r.skipped?.length) warnings.push("채우지 못한 항목 · " + r.skipped.join(", "));
        if (r.alert_ok === false) warnings.push("특보 자료를 받지 못했습니다.");
        if (r.age > 1800) warnings.push("조회한 지 30분이 지났습니다.");
        const quantities = text => (String(text).normalize("NFKC").replace(/\s+/g, "").match(/[+−-]?\d+(?:[.,]\d+)*\s*(?:㎜|mm|㎝|cm|℃|도|명|건|시간|시|분|%|°C)?/gi) || []).join("|");
        for (const c of changes) if (quantities(c.from) !== quantities(c.to)) warnings.push(c.at + " · 숫자 또는 단위 변경 확인");
        const label = [warnings.length && "확인 " + warnings.length, changes.length && "변경 " + changes.length].filter(Boolean).join(" · ") || "반영 완료";
        current = { snapshot: r.snapshot, tm: r.tm, changes, warnings, label };
      } catch (e) {
        if (!this.valid(id)) return;
        error = e?.message || String(e);
        pane.querySelectorAll(".dwload,.dz").forEach(n => n.remove());
        pane.insertAdjacentHTML("beforeend", `<div role="alert" class="rv-error">${doc.querySelector("img") ? "이전 미리보기입니다. " : ""}${esc(error)} <button type="button">다시 시도</button></div>`);
        pane.querySelector(".rv-error button").onclick = retry;
      }
      update();
    },
    async save(write) {
      if (ok.disabled || !current || saving) return;
      const item = current;
      saving = true; update();
      try {
        if ((item.changes.length || item.warnings.length) && !await inspect(item, true)) return;
        if (!ov.isConnected || current !== item || pending) return;
        await write();
        if (ov.isConnected && current === item && !pending) return { _snapshot: item.snapshot, _tm: item.tm };
      } catch (e) { toast("저장 못 함 · " + esc(e.message || e), 6000); }
      finally { saving = false; update(); }
    },
  };
}

async function dailyDlg(force, peek) {
  const P = (fn, ...a) => API.p("opt_daily", fn, a).then(r => { if (!r?.ok) throw new Error(r?.err || "실패"); return r.v; });
  let v = {}; try { v = (await P("읽기"))?.v || {}; } catch { }
  const t = dailyT(), ymd = t.slice(0, 8), yy = t.slice(2, 8), M = +t.slice(4, 6), D = +t.slice(6, 8), 날 = `${M}. ${D}.`;
  const base = p => (p || "").split(/[\\/]/).pop().trim().replace(/^(fire|mois)__/, "");   // 서버에 받아 둔 이름은 머리 뗌
  const forDay = {
    fire: p => { const n = base(p); return !!n && (n.includes(`(${M}. ${D}.`) || n.includes(`(${String(M).padStart(2, "0")}. ${String(D).padStart(2, "0")}.`)); },
    mois: p => base(p).startsWith(yy),
  };
  const p2on = true, skipKey = `skip:${ymd}`;
  const mine = v.pick_day === ymd;   // 이 보고일로 고른 것 — 다른 날 파일이어도 그대로(2026-12-13)
  if (!force && (mine || ((v.p1_fire === skipKey || forDay.fire(v.p1_fire)) && (!p2on || forDay.mois(v.p2_mois))))) return true;   // 그날 이미 골랐다
  if (peek) return false;                                                     // 웹 [만들기] — 골랐나만 묻는다
  const S2 = {
    fire: { path: "", keep: false, m: null, skip: v.p1_fire === skipKey, tried: false },
    mois: { path: "", keep: false, m: null, tried: false },
  };
  if (v.p1_fire && v.p1_fire !== skipKey && (mine || forDay.fire(v.p1_fire))) Object.assign(S2.fire, { path: v.p1_fire, keep: true });
  if (v.p2_mois && (mine || forDay.mois(v.p2_mois))) Object.assign(S2.mois, { path: v.p2_mois, keep: true });
  let ai = (mine && Array.isArray(v.p1_ai) ? v.p1_ai : []).filter(x => !(x.flags || []).includes("실명_가림") && !/○○(고속도로|터널|지점|IC)|○○[^\s]*k?지점/.test((x.body || []).join(" ")));   // 예전에 이름을 가려 둔 답은 버린다(원문으로 — 2026-12-14)
  let ai2 = mine && v.p2_ai && typeof v.p2_ai === "object" && !Array.isArray(v.p2_ai) ? v.p2_ai : null;   // 🤖 2쪽 다듬은 글 {blocks, accidents}   // 🤖 AI 고르기 답 [{key, body, reason, flags}]
  const LIVEP = !!window.__TAURI__ && !!window.PANELS?.opt_daily;   // PC — 오른쪽을 실시간(기상 자료까지)으로, 서랍을 거치지 않는다(사용자 2026-12-13 "한 번에")
  return new Promise(done => {
    const ov = document.createElement("div"); ov.className = "crop-ov";
    const BOARD = { fire: "https://www.gnfire.go.kr/gnfire/na/ntt/selectNttList.do?mi=292&bbsId=1", mois: "https://www.mois.go.kr/frt/bbs/type001/commonSelectBoardList.do?bbsId=BBSMSTR_000000000336" };
    const HH = (t.slice(8, 10) || "06");
    const 요일 = "일월화수목금토"[new Date(+t.slice(0, 4), M - 1, D).getDay()];
    /* 원자료 칸 — 제목 옆 작은 회색 파일 이름(누르면 열기) · [파일] [홈페이지] 🔗 · AI */
    const sec = (k, 제목, pg) => `<section data-src="${k}" data-pg="${pg}" data-hl="${k}"><h3 class="dh">${제목}<a class="dnm" href="#" title="받은 파일 열기"></a></h3>
      <div class="row dsb"><button class="btn sm" data-q="pick" data-s="${k}">${window.__TAURI__ ? "파일" : "파일 올리기"}</button><button class="btn sm" data-q="get" data-s="${k}" title="홈페이지 게시판에서 그날 파일을 받습니다">홈페이지</button><a class="dgo" href="#" data-url="${BOARD[k]}" title="홈페이지 게시판을 직접 열어 보기">🔗</a><span style="flex:1"></span>${k === "fire" ? `<label class="dskl" title="1쪽 「상황관리 현황」을 서식 견본 그대로 둡니다"><input type="checkbox" class="dskip"${S2.fire.skip ? " checked" : ""}> 견본 그대로</label><button class="btn sm dai" data-q="ai" title="보고서 서버의 AI 가 4~5개를 고르고 내용 칸 글을 다듬습니다(10초쯤)">✨ AI로 고르기</button>` : ""}</div>
      <div class="dsum"></div><div class="dls"></div></section>`;
    ov.innerHTML = `<div class="crop-box ddlg dv3" role="dialog" aria-label="일일상황보고 ${esc(날)}">
      <div class="dl"><div class="dls2">
        <div class="dtb"><h2 class="dtt">일일상황보고<span>${esc(날)}(${요일})</span></h2>${LIVEP ? `<div class="dbw"><span class="dbs">기상청 발표 시각</span><div class="dbx"></div></div>` : ""}</div>
        ${LIVEP ? `<section data-src="wx" data-pg="1"><h3 class="dh">☁️ 기상<span class="dhb"><span class="dwxst"></span><button class="dib" data-q="wxopt" title="기상 옵션(날씨 칸 · 강수량 · 다우지점 · 특보)">⚙</button></span></h3>
          <div class="dcard dwxs" data-hl="wx"><div class="dch"><b>기상상황</b><span style="flex:1"></span><span class="dseg dwv"><b data-wv="raw" class="on">원문</b><b data-wv="ai">✨ 다듬은 글</b><b data-wv="diff">비교</b></span><button class="dib sm" data-q="wxp" title="다듬기 프롬프트">⚙</button></div>
            <div class="dpe" hidden><div class="hint" style="margin-bottom:6px">기상상황 글을 AI가 다듬을 때 따르는 말 — 설정에 저장됩니다</div><textarea class="dpt2" spellcheck="false"></textarea>
              <div class="row" style="margin-top:8px"><a href="#" class="dlnk" data-q="wxp0">기본값으로</a><span style="flex:1"></span><button class="btn sm" data-q="wxpx">닫기</button><button class="btn sm pri" data-q="wxps">저장하고 다시 다듬기</button></div></div>
            <div class="dwxt"><div class="hint" style="padding:6px 4px">자료 받는 중…</div></div><div class="dwz"><span><i class="spin"></i>AI가 다듬는 중</span></div></div>
          <div class="dcard" data-hl="rain" style="margin-top:12px"><div class="dch"><b>현재기온 및 강수량</b><span class="dqt"></span><button class="dupd" data-q="wxnew" title="스방 강우/강풍(평균강수량 · 다우지점)과 ${HH}시 관측 기온 · 특보를 새로 받습니다. 스방 ${HH}시 자료는 ${HH}:20쯤 나옵니다"><i>↻</i>${HH}시 갱신</button><span style="flex:1"></span><button class="dsrt" data-q="src" title="강수량 자료 — 누르면 바꿉니다"><i></i><span>스방</span><em>⇄</em></button></div>
            <div class="dwt"><div class="hint" style="padding:8px 4px">자료 받는 중…</div></div></div>
          <div class="dwxo" hidden><div class="dwxbox"></div></div></section>` : ""}
        ${sec("fire", "🚒 상황처리현황", 1)}
        ${sec("mois", "🏛️ 행안부 상황", 2)}
      </div></div>
      <div class="dr"><div class="dp"><div class="dpp"></div></div>
        <span class="dpst">미리보기 준비 중…</span>
        <div class="dfl dpn"><button data-q="pg"><span class="dpl">1 / 2</span><b class="dpt">다음 쪽 →</b></button></div>
        <div class="dfl dfab"><button class="btn" data-q="tmp" title="고른 것 · 옵션을 저장해 두고 창은 그대로 — 다시 열면 이어서">임시저장</button><button class="btn pri" data-q="ok">만들기</button></div>
        <button class="dx" data-q="x" title="닫기(Esc) — 만들지 않고 창을 닫습니다">✕</button>
        <div class="dload" hidden><i>✨</i><span></span></div>
        <button class="dtp" data-q="tpl" title="서식(템플릿) 파일을 한글로 열어 직접 고칩니다 — 굵기 · 칸 너비 같은 것">서식 변경</button>
        <div class="dtpm" hidden></div>
        <div class="dlp" hidden></div>
      </div></div>`;
    document.body.append(ov);
    const sourceWarnings = () => {
      const warnings = [];
      for (const [key, title] of [["fire", "소방"], ["mois", "행안부"]]) {
        const src = S2[key];
        if (src.skip) continue;
        if (!src.m) warnings.push(title + " 원자료를 확인하지 못했습니다.");
        else if (src.wrongDay) warnings.push(title + " 원자료의 날짜를 확인하세요.");
      }
      return warnings;
    };
    // 일일상황보고의 검토는 선택 사항이다. 자료 조회와 AI가 끝나기 전에도 만들 수 있다.
    const review = LIVEP ? liveReview(ov, () => { wantFresh = true; preview(); }, { advisory: true, sourceWarnings }) : null;
    const box = ov.querySelector(".ddlg"), pv = ov.querySelector(".dpp"), pst = ov.querySelector(".dpst"), cnt = document.createElement("i");
    let R = [v.rain1 ?? "1", v.rain2 ?? "0"].map(x => +x || 0).filter(x => x > 0);   // 강수량 줄 — N일간(N일 앞 00시부터)
    const PROMPT0 = WX_PROMPT0;
    const WX = { mode: v.wx_pick === "ai" ? "ai" : "raw", view: v.wx_pick === "ai" ? "ai" : "raw", now: v.wx_day === ymd ? v.wx_now || "" : "", d1: v.wx_day === ymd ? v.wx_d1 || "" : "", d2: v.wx_day === ymd ? v.wx_d2 || "" : "", prc: v.wx_day === ymd ? v.wx_prc || "" : "", prompt: wxPrompt(v.wx_prompt), ran: false, busy: false, src: v.wx_day === ymd && v.wx_src && typeof v.wx_src === "object" ? v.wx_src : {} };
    let dawOn = v.daw_show !== false, dawEd = false, logoSel = "", PG = 1, lastR = null, wxAll = false;
    const el = k => ov.querySelector(`section[data-src="${k}"]`);
    const picks = (k, g) => [...(el(k)?.querySelectorAll(`${g ? `.p2g[data-k="${g}"] ` : ""}input[type=checkbox]:not(.dskip):checked`) || [])].map(i => i.value);
    const sameAI = () => { const a = ai.map(x => x.key).sort().join("\n"), b = picks("fire").sort().join("\n"); return !!a && a === b; };
    const wxVals = () => ({ wx_pick: WX.mode, wx_day: ymd, wx_now: WX.now, wx_d1: WX.d1, wx_d2: WX.d2, wx_prc: WX.prc, wx_src: WX.src });
    const values = () => ({
      pick_day: ymd, pick_at: Date.now(), p1_ai: sameAI() ? ai.map(x => ({ key: x.key, body: x.body })) : [],
      p1_fire: S2.fire.skip ? skipKey : S2.fire.path, p1_pick: picks("fire"),
      rain1: String(R[0] || 0), rain2: String(R[1] || 0), daw_show: dawOn,
      ...wxVals(), ...(logoSel ? { logo: logoSel } : {}),
      ...(p2on ? { p2_mois: S2.mois.path, p2_pick_b: picks("mois", "p2_pick_b"), p2_pick_a: picks("mois", "p2_pick_a"), p2_pick_x: picks("mois", "p2_pick_x"), p2_ai: ai2 || {} } : {}),
    });
    /* 오른쪽 — 고른 대로 서식을 채워 쪽마다(늦게 온 옛 답은 버린다) */
    let seq = 0, tmr = 0, urls = [], wxEl = null, gotWx = false, wantFresh = false;
    const wxOpts = () => wxEl && window.OPT ? OPT.read(wxEl) : {};
    const URLS = { 개황: "https://www.weather.go.kr/w/weather/forecast/short-term.do", 단기: "https://www.weather.go.kr/w/weather/forecast/short-term.do", 중기: "https://www.weather.go.kr/w/weather/forecast/mid-term.do", 특보: "https://www.weather.go.kr/w/weather/warning/status.do" };
    const showBasis = r => {                                 // 쓴 자료가 언제 기준인지 — 오른쪽 위 작은 칸 · 기온 강수량 표
      lastR = r;
      const bx = ov.querySelector(".dbx"), st = ov.querySelector(".dwxst"); if (!bx) return;
      const find = re => (r.basis || []).find(x => re.test(x.name || ""));
      bx.innerHTML = [["개황", /기상개황|통보문/], ["단기", /단기예보/], ["중기", /중기/], ["특보", /특보/]].map(([k, re]) => {
        const x = find(re), h = (x?.at || "").match(/(\d{1,2})시/);
        return `<a href="#" data-url="${URLS[k]}" title="${esc(x ? `${x.name} ${x.at}` : `${k} 못 받음`)} — 기상청에서 보기"><i>${k}</i><b${h ? "" : ' class="no"'}>${h ? h[1].padStart(2, "0") : "—"}<small>${h ? "시" : ""}</small></b></a>`;
      }).join("");
      const warn = (r.log || []).filter(l => /^(⚠|📢)/.test(l));
      st.textContent = warn.length ? `알림 ${warn.length}` : ""; st.title = (r.log || []).join("\n");
      st.classList.toggle("warn", r.age > 1800 || !!warn.length);
      const q = ov.querySelector(".dqt"); if (q) { q.textContent = r.when ? `${r.when} 조회` : ""; q.title = r.age > 1800 ? "받은 지 30분이 넘었습니다" : ""; q.classList.toggle("old", r.age > 1800); }
      drawWx();
      // 다듬은 글의 원문이 지금 원문과 다르면(기상청 새 발표) 버리고 다시 다듬는다 — 옛 원문을 다듬은 글이 남던 것(사용자 2026-12-15)
      if (["now", "d1", "d2", "prc"].some(k => WX[k] && (WX.src[k] || "").trim() !== (r.wxtext?.[k] || "").trim())) { ["now", "d1", "d2", "prc"].forEach(k => WX[k] = ""); WX.src = {}; WX.ran = false; WX.previous = null; }
      drawWxText();
      if (!WX.ran && !WX.now && !WX.d1 && !WX.d2 && !WX.prc && WX.mode === "ai" && (r.wxtext?.now || r.wxtext?.d1)) wxAI(true);   // 그날 다듬은 글이 없으면 한 번 저절로
    };
    /* 기상상황 — 원문 · ✨ 다듬은 글(손으로 고침) · 비교(빠진 곳 빨강 · 더한 곳 초록) */
    const sup = h => h.replace(/\((\d{1,2}~\d{1,2}시?)\)/g, "<sup>($1)</sup>");
    const diffH = (a, b) => {                                // 낱말 단위 LCS
      const x = a.split(/(\s+)/), y = b.split(/(\s+)/), n = x.length, m = y.length;
      const L = Array.from({ length: n + 1 }, () => new Uint16Array(m + 1));
      for (let i = n - 1; i >= 0; i--) for (let j = m - 1; j >= 0; j--) L[i][j] = x[i] === y[j] ? L[i + 1][j + 1] + 1 : Math.max(L[i + 1][j], L[i][j + 1]);
      let i = 0, j = 0, o = "";
      while (i < n && j < m) { if (x[i] === y[j]) { o += esc(x[i]); i++; j++; } else if (L[i + 1][j] >= L[i][j + 1]) { if (x[i].trim()) o += `<del>${esc(x[i])}</del>`; else o += x[i]; i++; } else { if (y[j].trim()) o += `<ins>${esc(y[j])}</ins>`; else o += y[j]; j++; } }
      while (i < n) { if (x[i].trim()) o += `<del>${esc(x[i])}</del>`; i++; } while (j < m) { if (y[j].trim()) o += `<ins>${esc(y[j])}</ins>`; j++; }
      return o;
    };
    const wxRaw = k => lastR?.wxtext?.[k] || "", wxMine = k => WX[k] || lastR?.wxtext?.[k + "_rule"] || wxRaw(k);
    const drawWxText = () => {
      const b = ov.querySelector(".dwxt"); if (!b || !lastR?.wxtext) return;
      ov.querySelectorAll(".dwv b").forEach(x => x.classList.toggle("on", x.dataset.wv === WX.view));
      const row = (k, 이름) => {
        const raw = wxRaw(k); if (!raw) return "";
        const body = WX.view === "raw" ? esc(raw) : WX.view === "diff" ? diffH(raw, wxMine(k)) : esc(wxMine(k));
        return `<div class="wl"><em>${이름}</em><div class="tx" data-k="${k}"${WX.view === "ai" ? ' contenteditable="true" spellcheck="false"' : ""}>${sup(body).replace(/\n/g, "<br>")}</div></div>`;
      };
      const ref = lastR.wxtext.ref ? `<details class="wref"><summary>기상전망 원문 <i>참고 — 보고서에 넣지 않음</i></summary><div>${sup(esc(lastR.wxtext.ref)).replace(/\n/g, "<br>")}</div></details>` : "";
      const ch = ["now", "d1", "d2", "prc"].filter(k => wxRaw(k) && wxRaw(k) !== wxMine(k)).length;
      b.innerHTML = row("now", "현황") + row("d1", `오늘 ${M}.${D}.`) + row("d2", (() => { const x = new Date(+t.slice(0, 4), M - 1, D + 1); return `내일 ${x.getMonth() + 1}.${x.getDate()}.`; })()) + row("prc", "강수량") + (lastR.wxtext.same ? `<div class="wl"><em>내일</em><div class="tx" style="color:var(--ink3);font-size:12.5px">오늘과 같은 글(이틀 묶음) — 내일 칸은 비웁니다 · 칸 합치기는 나중에 조판 후처리에서</div></div>` : "") + ref + (WX.view === "ai" ? `<p class="dwn">${WX.now || WX.d1 || WX.d2 ? "✨ AI가 다듬은 글" : "규칙으로 다듬은 글"}${ch ? "" : " · 바뀐 곳 없음"} · 글을 눌러 바로 고칠 수 있습니다<a href="#" class="dlnk" data-q="wxai">✨ 다시 다듬기</a></p>${wxAskH(WX)}` : WX.view === "raw" ? `<p class="dwn">원문 그대로 넣습니다</p>` : "");
      wxAskBind(b, (s, share) => wxAI(false, s, share), WX, () => {
        drawWxText(); preview();
        P("저장", wxVals()).catch(er => toast("복원한 글 저장 실패 · " + esc(er.message), 5000));
      });
      b.querySelectorAll("[contenteditable]").forEach(d => d.onblur = () => {
        const t = d.innerText.replace(/ /g, " ").trim(); if (t === wxMine(d.dataset.k)) return;
        WX[d.dataset.k] = t; WX.src = Object.fromEntries(["now", "d1", "d2", "prc"].map(k => [k, wxRaw(k)]));
        P("저장", { wx_day: ymd, wx_now: WX.now, wx_d1: WX.d1, wx_d2: WX.d2, wx_prc: WX.prc, wx_src: WX.src, wx_pick: WX.mode }).catch(() => { });
        zone("wx"); preview();
      });
    };
    const track = p => review ? review.wait(p) : p;
    const wxAI = (auto, ask, share) => track(doWxAI(auto, ask, share));
    const doWxAI = async (auto, ask, share = false) => {
      if (WX.busy || !lastR?.wxtext) return;
      const texts = { now: wxRaw("now"), d1: wxRaw("d1"), d2: wxRaw("d2"), prc: wxRaw("prc") }; if (!texts.now && !texts.d1 && !texts.d2 && !texts.prc) return;
      WX.busy = true; WX.ran = true; ov.querySelector(".dwxs")?.classList.add("busy"); aiSay(ask ? "AI가 말씀대로 고치는 중" : "AI가 기상 글 다듬는 중");
      try {
        const r = await P("기상다듬기", { texts, prompt: WX.prompt, ...(ask ? { ask, share, prev: Object.fromEntries(Object.keys(texts).map(k => [k, wxMine(k)])) } : {}) });
        if (r?.ok === false) throw new Error(r.error || "서버 AI 실패");
        if (!ov.isConnected || Object.entries(texts).some(([k, text]) => wxRaw(k) !== text)) return;
        WX.previous = auto ? null : { src: WX.src, ...Object.fromEntries(Object.keys(texts).map(k => [k, WX[k]])) };
        if (ask) { WX.askDraft = ""; toast(r.saved ? "<b>✓</b> 고쳤습니다 — 이 말은 서버에 쌓여 다음 다듬기부터 모든 PC가 씁니다(⚙에서 보고 지우기)" : share ? "고쳤지만 공통 지시를 저장하지 못했습니다" : "이번 요청에만 적용했습니다", 6000); }
        for (const k of ["now", "d1", "d2", "prc"]) WX[k] = String(r.texts?.[k] || "").trim();
        WX.mode = "ai"; WX.view = "ai"; WX.src = texts;
        P("저장", { wx_day: ymd, wx_now: WX.now, wx_d1: WX.d1, wx_d2: WX.d2, wx_prc: WX.prc, wx_src: WX.src, wx_pick: "ai" }).catch(() => { });
        zone("wx"); preview();
      } catch (er) { if (!auto) toast(`<b style="color:var(--bad)">AI 다듬기 못 함</b> ${esc(er?.message || er)} — 규칙으로 다듬은 글을 넣습니다`, 7000); }
      finally { WX.busy = false; ov.querySelector(".dwxs")?.classList.remove("busy"); aiSay(null); drawWxText(); }
    };
    /* 현재기온 및 강수량 — 한 줄(창원 ~ 합천), 좁으면 가운데 … · 누르면 펼침 */
    const fmt = x => x == null ? "-" : (+x).toFixed(1);
    const srcNow = () => (wxEl ? OPT.val(wxEl, "daily_rain_src") : null) || v.daily_rain_src || (v.rain_report_basis === false ? "kma" : "bangjae");
    const drawWx = () => {
      const tb = ov.querySelector(".dwt"), w = lastR?.wx; if (!tb || !w) return;
      const bang = srcNow() === "bangjae" && window.BJ !== false, sub = (w.src || []).some(x => /대신|못 씀|닿지 않음/.test(x.at || ""));
      const sb = ov.querySelector(".dsrt");
      if (sb) { sb.classList.toggle("kma", !bang); sb.classList.toggle("sub", bang && sub); sb.querySelector("span").textContent = bang ? (sub ? "스방 → AWS" : "스방") : "기상청"; sb.title = bang ? (sub ? "스방에 닿지 않아 기상청 AWS 로 넣었습니다 — 누르면 기상청으로" : "강수량: 스방 — 누르면 기상청 AWS 로") : "강수량: 기상청 AWS — 누르면 스방으로"; }
      const n = w.regions.length, fit = Math.max(5, Math.floor(((tb.clientWidth || 520) - 84) / 44));
      const all = [...Array(n).keys()], blocks = [];
      if (fit >= n) blocks.push(all);
      else if (wxAll) for (let i = 0; i < n; i += fit) blocks.push(all.slice(i, i + fit));
      else { const a = Math.ceil((fit - 1) / 2), b = fit - 1 - a; blocks.push([...all.slice(0, a), -1, ...all.slice(n - b)]); }
      const gap = '<td class="gap" title="전 시군 펼치기">…</td>';
      let h = blocks.map(ix => `<table class="dwtb${wxAll ? " open" : ""}"><tr><th></th>${ix.map(i => i < 0 ? gap.replace(/td/g, "th") : `<th>${esc(w.regions[i])}</th>`).join("")}</tr>
        <tr><th class="lab">기온(℃)</th>${ix.map(i => i < 0 ? gap : `<td>${fmt(w.temp[i])}</td>`).join("")}</tr>
        ${w.rows.map((r, ri) => `<tr class="rain"><th class="lab"><span class="per" data-ri="${ri}" title="${esc(r.start ? `${r.start.slice(4, 6)}.${r.start.slice(6, 8)}. 00시부터` : "")} — 눌러 기간 바꾸기">${esc(r.label)}<i>▾</i>${r.end && r.end !== HH ? `<em class="rend" title="${HH}시 자료가 아직 없어 ${r.end}시까지 넣었습니다 — ${HH}시가 지나면 [${HH}시 갱신]">~${r.end}시</em>` : ""}</span><span class="rm" data-ri="${ri}" title="이 줄 빼기">−</span></th>${ix.map(i => i < 0 ? gap : `<td>${fmt(r.vals[i])}</td>`).join("")}</tr>`).join("")}</table>`).join("");
      if (wxAll && fit < n) h += `<div class="fold" data-q="fold">접기 ⌃</div>`;
      if (R.length < 2) h += `<div class="addr" data-q="addr"><i>+</i>강수량 줄 더하기</div>`;
      const d = (w.daw || []).map(x => `${esc(String(x.sigun || "").replace(/[시군]$/, ""))}${esc(x.name || "")} <b>${fmt(x.mm)}</b>`).join(" · ");
      h += `<div class="dwr"><label class="dwc${dawOn ? "" : " off"}"><input type="checkbox" class="dawc"${dawOn ? " checked" : ""}><span>다우지점 : ${d || "비 온 곳 없음"}${d ? " mm" : ""}</span></label><button class="dwe${dawEd ? " act" : ""}" data-q="dawe" title="다우지점 고르는 법 — 자료 · 시군당 · 전체 개수">수정</button></div>`;
      if (dawEd) {                                          // 다우지점 고르는 법 — 스방(강우/강풍 보고서)이면 그 화면의 3곳 고정
        const fixed = srcNow() === "bangjae" && window.BJ !== false, ov2 = k => wxEl ? OPT.val(wxEl, k) : v[k];
        const ds = ov2("daw_src") || "kma";
        h += `<div class="dwp">${fixed ? `<div class="hint">강수량이 <b>스방(강우/강풍 보고서)</b>이라 그 화면의 다우지점 <b>3곳 고정</b>입니다. 기상청으로 바꾸면 고를 수 있습니다.</div>`
          : `<div class="row"><span class="dwk">자료</span><span class="dseg"><b data-dsrc="kma" class="${ds === "kma" ? "on" : ""}">기상청 AWS(53)</b><b data-dsrc="bangjae" class="${ds === "bangjae" ? "on" : ""}">스방 데이터(265)</b></span></div>
            <div class="row"><span class="dwk">개수</span>시군당 <input type="number" class="dwn1" min="1" max="9" value="${esc(String(ov2("daw_per_sigun") ?? 2))}"> 개 · 전체 <input type="number" class="dwn2" min="1" max="30" value="${esc(String(ov2("daw_total") ?? 10))}"> 개소까지<span style="flex:1"></span><button class="btn sm pri" data-q="dawok">적용</button></div>`}</div>`;
      }
      tb.innerHTML = h;
      tb.classList.remove("busy");
    };
    const perPop = (anchor, ri) => {                         // 기간 — N일간 숫자로(N일 앞 00시부터)
      ov.querySelectorAll(".perp").forEach(x => x.remove());
      const p = document.createElement("div"); p.className = "perp";
      const cur = R[ri] || 1, txt = n => { const d = new Date(+t.slice(0, 4), M - 1, D - n); return `${d.getMonth() + 1}.${d.getDate()}. 00시 ~ ${M}.${D}. ${HH}시`; };
      p.innerHTML = `<div class="pr"><input type="number" min="1" max="31" value="${cur}"><span>일간</span><button class="btn sm pri">확인</button></div><p class="hint">${txt(cur)}</p>`;
      anchor.append(p);
      const inp = p.querySelector("input"), hint = p.querySelector("p");
      const ok = () => { const n = Math.round(+inp.value); if (n >= 1 && n <= 31) { R[ri] = n; p.remove(); rainBusy(); preview(); } };
      p.addEventListener("click", e => e.stopPropagation());
      inp.oninput = () => { const n = +inp.value; hint.textContent = n >= 1 && n <= 31 ? txt(n) : "1~31 사이 숫자"; };
      inp.onkeydown = e => { if (e.key === "Enter") ok(); if (e.key === "Escape") { e.stopPropagation(); p.remove(); } };
      p.querySelector("button").onclick = ok;
      setTimeout(() => { inp.focus(); inp.select(); });
    };
    const rainBusy = () => { ov.querySelector(".dwt")?.classList.add("busy"); zone("rain"); };
    let drawN = 0, svgs = [];
    const pgEls = () => [...pv.querySelectorAll(".dpg")];
    const draw = async (r, rev) => {
      const my = ++drawN, pages = r.pages || [];
      const jobs = pages.map((sv, i) => {
        if (svgs[i] === sv && pgEls()[i]) return null;          // 그대로인 쪽은 손대지 않는다
        const u = URL.createObjectURL(new Blob([sv], { type: "image/svg+xml" })), m = new Image(); m.src = u; m.alt = `${i + 1}쪽 미리보기`;
        return m.decode().catch(() => { }).then(() => ({ i, m, u, sv }));
      });
      const got = (await Promise.all(jobs)).filter(Boolean);
      if (my !== drawN || !ov.isConnected || (review && (rev ? !review.valid(rev) : gotWx))) { got.forEach(g => URL.revokeObjectURL(g.u)); return; }   // 그새 더 새 것이 왔다
      for (const g of got) {
        let el = pgEls()[g.i];
        if (!el) { el = document.createElement("div"); el.className = "dpg"; el.innerHTML = `<span class="dpgb">${g.i + 1}쪽 ${g.i === 0 ? "기상 · 소방" : "행안부"}</span>`; pv.append(el); }
        const old = el.querySelector("img"); if (old) { URL.revokeObjectURL(old.src); old.replaceWith(g.m); } else el.prepend(g.m);
        if (g.i === PG - 1) markEditedLine(el, svgs[g.i], g.sv);
        svgs[g.i] = g.sv; urls[g.i] = g.u; anchors[g.i] = null;
        if (g.i === 0) logoSpot(el, g.sv);
      }
      pgEls().slice(pages.length).forEach(e => { URL.revokeObjectURL(e.querySelector("img")?.src || ""); e.remove(); });
      svgs.length = pages.length; urls.length = pages.length;
      pv.querySelectorAll(".dz").forEach(z => { z.classList.remove("on"); z.classList.add("done"); setTimeout(() => z.remove(), 900); });
      showPage(); if (hlK) hl(hlK, false);
    };
    /* 쪽 안 자리 — SVG 글자 줄에서 찾는다(기상 상황 · 현재기온 · 재난안전 · 상황처리현황). 못 찾으면 쪽 전체 */
    const anchors = [];
    const lines = i => {
      if (anchors[i]) return anchors[i];
      const d = new DOMParser().parseFromString(svgs[i] || "<svg/>", "image/svg+xml"), sv = d.documentElement;
      const vb = (sv.getAttribute("viewBox") || "").split(/[\s,]+/).map(Number), H = vb[3] || +sv.getAttribute("height") || 1;
      const by = new Map();
      d.querySelectorAll("text").forEach(t => { const y = Math.round(+t.getAttribute("y") || 0); by.set(y, (by.get(y) || "") + t.textContent); });
      const ls = [...by.entries()].sort((a, b) => a[0] - b[0]).map(([y, s]) => ({ y, s: s.replace(/\s+/g, "") }));
      // 무늬 · 정의 속 그림(x · y 없이 0,0 으로 읽힌다)은 빼고 — 로고 누름 영역이 쪽 왼쪽 위 구석에 생겨 로고를 눌러도 안 바뀌었다(사용자 2026-12-15)
      const imgs = [...d.querySelectorAll("image")].filter(m => m.hasAttribute("x") && m.hasAttribute("y") && !m.closest("defs, pattern, clipPath, mask, symbol")).map(m => ({ x: +m.getAttribute("x") || 0, y: +m.getAttribute("y") || 0, w: +m.getAttribute("width") || 0, h: +m.getAttribute("height") || 0 }));
      return anchors[i] = { H, W: vb[2] || +sv.getAttribute("width") || 1, ls, imgs };
    };
    const yOf = (a, re, after = 0) => a.ls.find(l => l.y > after && re.test(l.s))?.y;
    const ZONES = {
      wx: a => [yOf(a, /기상상황/), yOf(a, /현재기온/)],
      rain: a => { const y = yOf(a, /현재기온/); return [y, yOf(a, /재난안전상황관리|상황처리현황/, y || 0)]; },
      fire: a => [yOf(a, /상황처리현황/), a.H],
      page: a => [0, a.H],
      wxall: a => { const y = yOf(a, /기상상황/); return [y, yOf(a, /재난안전상황관리|상황처리현황/, y || 0)]; },   // 기상 상자 전체(기상상황 ~ 현재기온 · 강수량)
    };
    const rect = (k, pg) => {                                   // 그 자리 — 쪽 높이에 대한 % [위, 높이]
      const a = lines(pg - 1);
      let [y0, y1] = (ZONES[k] || ZONES.page)(a);
      if (y0 == null) [y0, y1] = [0, a.H]; if (y1 == null || y1 <= y0) y1 = Math.min(a.H, y0 + a.H * .2);
      return [y0 / a.H * 100 - .6, (y1 - y0) / a.H * 100 + 1];
    };
    const zone = (k, pg = k === "mois" ? 2 : 1, label) => {      // 다시 그리는 동안 그 자리만 흐리게
      const el = pgEls()[pg - 1]; if (!el) return;
      const [top, hgt] = rect(k, pg);
      el.querySelectorAll(".dz").forEach(z => z.remove());
      const z = document.createElement("div"); z.className = "dz on";
      z.style.top = `${top.toFixed(2)}%`; z.style.height = `${hgt.toFixed(2)}%`;
      z.innerHTML = `<span><i class="spin"></i>${esc(label || { wx: "기상상황", rain: "강수량", fire: "사건", mois: "2쪽", logo: "로고" }[k] || "")} 다시 그리는 중</span>`;
      el.append(z);
    };
    /* 자료 받는 중 — 미리보기 기상 자리에 AI 풍 막(견본이 보이는 동안 '가만히 있나' 헷갈리지 않게, 사용자 2026-12-15) */
    const zoneWait = () => {
      const el = pgEls()[0]; if (!el || !svgs[0]) return;
      const [top, hgt] = rect("wxall", 1);
      el.querySelectorAll(".dz").forEach(z => z.remove());
      const z = document.createElement("div"); z.className = "dz on ai";
      z.style.top = `${top.toFixed(2)}%`; z.style.height = `${hgt.toFixed(2)}%`;
      z.innerHTML = `<span><i>✨</i>기상청 · 스방 자료 가져오는 중</span>`;
      el.append(z);
    };
    ZONES.logo = a => { const m = a.imgs.filter(m => m.y < a.H * .15).sort((p, q) => p.y - q.y)[0]; return m ? [m.y, m.y + m.h] : [0, a.H * .06]; };
    /* 로고 — 1쪽 위 그림 자리에 누름 영역 → 고르기(설정에도 저장) */
    const logoSpot = (el, sv) => {
      el.querySelector(".dlogo")?.remove();
      const a = lines(0), m = a.imgs.filter(m => m.y < a.H * .15 && m.w > a.W * .08).sort((p, q) => p.y - q.y)[0]; if (!m) return;
      const b = document.createElement("button"); b.className = "dlogo"; b.title = "로고 바꾸기";
      Object.assign(b.style, { left: `${m.x / a.W * 100}%`, top: `${m.y / a.H * 100}%`, width: `${m.w / a.W * 100}%`, height: `${m.h / a.H * 100}%` });
      b.onclick = e => { e.stopPropagation(); logoPop(b); };
      el.append(b);
    };
    const logoPop = b => {
      const lp = ov.querySelector(".dlp"), list = lastR?.logos || [], cur = logoSel || lastR?.logo || "";
      lp.innerHTML = list.map(n => `<div class="li${n === cur ? " sel" : ""}" data-n="${esc(n)}">${esc(n)}</div>`).join("") + `<div class="li add" data-add="1">＋ 그림 고르기… <small>PNG</small></div>`;
      const r = b.getBoundingClientRect(), o = ov.querySelector(".dr").getBoundingClientRect();
      Object.assign(lp.style, { left: `${r.left - o.left}px`, top: `${r.bottom - o.top + 6}px` }); lp.hidden = false;
      lp.onclick = async e => {
        e.stopPropagation();
        const it = e.target.closest(".li"); if (!it) return;
        let name = it.dataset.n;
        if (it.dataset.add) {
          const f = await API.pick_file("", ["그림 (*.png)"]); if (!f) return;
          try { const r2 = await API.p("set_general", "로고추가", [f]); if (!r2?.ok) throw new Error(r2?.err || "실패"); name = r2.v.name; if (lastR) lastR.logos = r2.v.logos; }
          catch (er) { toast(`<b style="color:var(--bad)">로고 못 더함</b> ${esc(er?.message || er)}`, 6000); return; }
        }
        lp.hidden = true; if (!name || name === cur) return;
        logoSel = name;
        try { await P("저장", { logo: name }); } catch { }        // 설정에도 저장(다음부터 이 로고 · 사용자 2026-12-14)
        zone("logo"); preview();
      };
    };
    /* 서식 변경 — 일일상황보고 서식(템플릿) 파일을 한글로 열어 직접 고친다(굵기 · 칸 너비 …, 사용자 2026-12-15).
       PC: 내 서식에 베껴 한글로 연다 → 저장하고 이 창으로 돌아오면 미리보기를 다시 그린다. 웹: 내려받기 · 올리기 */
    let tplBack = false;
    const tplMenu = async b => {
      const m = ov.querySelector(".dtpm");
      if (!m.hidden) { m.hidden = true; return; }
      // 카드에서 곧장 연 창은 서랍이 서식 목록(S.tpl)을 안 읽었다 — 늘 일일상황보고 서식을 따로 읽는다(사용자 2026-12-15 '서식 정보를 못 읽었습니다')
      const ts = await Promise.resolve(API.templates("daily")).catch(() => []) || [], t = ts.find(x => x.now) || ts[0];
      m.innerHTML = !t ? `<div class="hint">서식 정보를 못 읽었습니다</div>`
        : WEB ? `<button data-tq="get"><b>서식 내려받기</b><small>${esc(t.name)}</small></button><button data-tq="put"><b>고친 서식 올리기</b><small>한글에서 고친 .hwp · .hwpx</small></button>${t.custom ? `<button data-tq="reset"><b>원래 서식으로 되돌리기</b></button>` : ""}`
        : `<button data-tq="open"><b>한글로 열어 고치기</b><small>${t.custom ? "내 서식 · " : "실린 서식을 내 서식에 베껴서 · "}${esc(t.name)}</small></button>${t.custom ? `<button data-tq="reset"><b>원래 서식으로 되돌리기</b><small>고친 것은 지난 서식 폴더로</small></button>` : ""}<button data-tq="redo"><b>미리보기 다시 그리기</b><small>한글에서 저장한 뒤</small></button>`;
      m.hidden = false;
      m.onclick = async e => {
        e.stopPropagation();
        const a = e.target.closest("[data-tq]")?.dataset.tq; if (!a) return;
        m.hidden = true;
        if (a === "open") { tplBack = true; await openTpl(t.path); return; }
        if (a === "redo") { zone("page"); preview(); return; }
        await tplAct(a, "daily"); if (a === "reset") { zone("page"); preview(); }
      };
    };
    window.addEventListener("focus", () => { if (tplBack && ov.isConnected) { tplBack = false; zone("page"); preview(); } });
    /* 작성 중 — 왼쪽 카드에 손이 가면 오른쪽 그 자리에 테두리 + 띠지, 그 자리로 굴린다 */
    const HLN = { wx: "기상상황", rain: "현재기온 및 강수량", fire: "상황처리현황", mois: "행안부 상황" };
    let hlK = null;
    const hl = (k, roll) => {
      pv.querySelectorAll(".dhl").forEach(x => x.remove()); hlK = k; if (!k) return;
      const pg = k === "mois" ? 2 : 1, el = pgEls()[pg - 1]; if (!el || PG !== pg) return;
      const [top, hgt] = k === "mois" ? [0, 100] : rect(k, pg);
      const b = document.createElement("div"); b.className = "dhl";
      b.style.top = `${Math.max(0, top).toFixed(2)}%`; b.style.height = `${hgt.toFixed(2)}%`;
      b.innerHTML = `<span>✎ 작성 중 · ${esc(HLN[k] || "")}</span>`;
      el.append(b);
      if (roll) { const sc = ov.querySelector(".dp"), r = b.getBoundingClientRect(), o = sc.getBoundingClientRect(); if (r.top < o.top + 20 || r.bottom > o.bottom - 70) sc.scrollTo({ top: sc.scrollTop + r.top - o.top - 60, behavior: "smooth" }); }
    };
    const hlFrom = t => t?.closest?.(".dl [data-hl]")?.dataset.hl || null;
    let hlT = 0;
    ov.addEventListener("mouseover", e => { const k = hlFrom(e.target); if (k === hlK) return; clearTimeout(hlT); hlT = setTimeout(() => hl(k || hlFrom(document.activeElement), !!k), k ? 120 : 400); });
    ov.addEventListener("focusin", e => { const k = hlFrom(e.target); if (k && k !== hlK) hl(k, true); });
    const showPage = () => {
      const n = pgEls().length || 1; if (PG > n) PG = n;
      pgEls().forEach((e, i) => e.hidden = i !== PG - 1);
      ov.querySelectorAll("section[data-pg]").forEach(s => s.hidden = +s.dataset.pg !== PG);
      ov.querySelector(".dpl").textContent = `${PG} / ${Math.max(n, 2)}`;
      ov.querySelector(".dpt").textContent = PG === 1 ? "다음 쪽 →" : "← 앞 쪽";
    };
    let tick = 0, busy = false, again = false, wxReady = !LIVEP;
    /* 처음 — 견본 날씨로 서식부터 바로(기상 자료를 기다리며 빈 칸으로 두지 않는다 · 사용자 2026-12-13) */
    const quick = () => P("미리보기", values(), t).then(async q => { if (!gotWx) { await draw(q); if (!gotWx) zoneWait(); if (!busy) pst.textContent = `미리보기 — ${(q.pages || []).length}쪽 · 날씨 칸은 견본`; } }).catch(() => { });
    /* 가져오는 중 — 오른쪽 위 작은 AI 풍 알약(문서를 가리지 않게, 사용자 2026-12-15 "가져오는 건지 가만히 있는 건지") */
    const aiSay = t => { const d = ov.querySelector(".dload"); if (!d) return; if (!t) { d.hidden = true; return; } d.querySelector("span").textContent = t; d.hidden = false; };
    const preview = () => {
      if (!ov.isConnected) return;
      const rev = review?.start();
      clearTimeout(tmr);
      tmr = setTimeout(async () => {
        // 실시간은 한 번에 하나만 — 받는 중에 바뀐 것은 끝난 뒤 한 번 더(요청이 줄줄이 쌓여 마지막 것을 한참 기다리던 것), 기상 옵션 판이 그려진 뒤부터
        if (LIVEP && (busy || !wxReady)) { again = true; if (!gotWx) quick(); return; }
        const my = ++seq, fresh = wantFresh; wantFresh = false;
        clearInterval(tick);
        busy = LIVEP;
        if (LIVEP && (!gotWx || fresh)) {
          if (!gotWx) quick();
          const t0 = Date.now(), msg = () => `자료 받는 중 ${Math.round((Date.now() - t0) / 1000)}초`;
          const say = () => aiSay(`기상청 · 스방 자료 가져오는 중 · ${Math.round((Date.now() - t0) / 1000)}초`);
          zoneWait();
          pst.textContent = msg(); say(); tick = setInterval(() => { if (busy) { pst.textContent = msg(); say(); } }, 1000);
        } else { pst.textContent = svgs.length ? "다시 그리는 중…" : "미리보기 그리는 중…"; aiSay(svgs.length ? "다시 그리는 중" : "미리보기 그리는 중"); }
        clearTimeout(pst._t); pst.classList.remove("gone");
        let r, err = null;
        try { r = LIVEP ? await P("실시간", { ...wxOpts(), ...values() }, t, fresh) : await P("미리보기", values(), t); } catch (e) { err = e; }
        busy = false; clearInterval(tick);
        if (my === seq) aiSay(null);
        if (my === seq && (!review || review.valid(rev))) {
          if (err) pst.textContent = "⚠ 미리보기 못 그림 — " + (err?.message || err);
          else {
            if (LIVEP) { gotWx = true; showBasis(r); }
            await draw(r, rev);
            const n = (r.pages || []).length, sec = r.ms != null ? `${(r.ms / 1000).toFixed(1)}초` : "";
            pst.textContent = LIVEP && sec ? (r.fresh ? `자료 받음 · ${sec}` : `${sec}`) : `${n}쪽`;
            pst.title = LIVEP ? (r.fresh ? "기상청 · 스방 자료를 새로 받아 그린 시간" : `다시 그린 시간 — 자료는 ${r.when || "앞서"} 받은 것 그대로`) : "";
            clearTimeout(pst._t); pst.classList.remove("gone"); pst._t = setTimeout(() => pst.classList.add("gone"), 3000);
          }
        }
        await review?.finish(rev, r, err);
        if (again) { again = false; preview(); }
      }, 300);
    };
    /* 🤖 답 보이기 — set 이면 체크도 그대로 맞춘다 */
    const showAI = set => {
      const e = el("fire"); if (!e) return;
      e.querySelectorAll(".air").forEach(x => x.remove());
      for (const i of e.querySelectorAll(".dls input[type=checkbox]")) {
        const a = ai.find(x => x.key === i.value);
        if (set) i.checked = !!a;
        if (a) i.closest("label").querySelector("span").insertAdjacentHTML("beforeend", `<small class="air" style="color:var(--acc);white-space:normal">🤖 ${esc(a.reason || "")}${a.body?.length ? ` — 다듬은 글: ${esc(a.body.join(" / "))}` : ""}${a.flags?.length ? ` [${esc(a.flags.join(", "))}]` : ""}</small>`);
      }
    };
    /* 🤖 AI 고르기 · 다듬기(서버) — 소방 파일을 새로 고르면 저절로(사용자 2026-12-13 "기본으로"), 단추는 다시 돌리기 */
    let aiRun = 0;
    const runAI = auto => track(pickAI(auto));
    const pickAI = async auto => {
      const path = S2.fire.path, my = ++aiRun;
      const b = el("fire")?.querySelector("[data-q=ai]");
      const t0 = "🤖 AI로 고르기";
      if (b) { b.disabled = true; b.textContent = "🤖 AI가 고르고 다듬는 중…"; }
      try {
        const r = await P("AI고르기", path);
        if (my !== aiRun || S2.fire.path !== path) return;   // 그 사이 다른 파일을 골랐다
        ai = r.picks || []; showAI(true); count(); zone("fire"); preview();
        toast(`🤖 AI가 ${ai.length}개를 고르고 글을 다듬었습니다 — 이유는 항목 아래에. 체크를 바꾸면 그 줄은 원문으로 들어갑니다`, 6000);
      } catch (er) {
        if (my === aiRun) toast(`<b style="color:var(--bad)">AI 고르기 못 함</b> ${esc(er?.message || er)}${auto ? " — 점수로 고른 것 그대로 둡니다" : ""}`, 8000);
      } finally { if (b && my === aiRun) { b.disabled = false; b.textContent = t0; } }
    };
    /* 🤖 2쪽 — 행안부 글을 서버 AI 가 보고서체로 다듬는다(줄 수 · 숫자는 그대로, 검사에 떨어진 줄은 원문). 파일을 고르면 저절로 */
    let ai2Run = 0;
    const aiNote = (n, msg) => { const e = el("mois")?.querySelector(".dsum"); if (e) e.innerHTML = msg || (n != null ? `🤖 AI가 글 <b>${n}줄</b>을 다듬었습니다 — 오른쪽 미리보기 · 만든 문서에 들어갑니다` : ""); };
    const runAI2 = () => track(polishAI());
    const polishAI = async () => {
      const path = S2.mois.path, my = ++ai2Run;
      if (!path) return;
      aiNote(null, "🤖 AI가 행안부 글을 다듬는 중…(10초쯤)"); aiSay("AI가 행안부 글 다듬는 중");
      try {
        const r = await P("AI다듬기", path);
        if (my !== ai2Run || S2.mois.path !== path) return;
        ai2 = { blocks: r.blocks || [], accidents: r.accidents || [], panels: Array.isArray(r.panels) ? r.panels : null, changed: r.changed || 0 };
        aiNote(ai2.changed); panelAI(); zone("mois"); preview();
      } catch (er) { aiSay(null); if (my === ai2Run) aiNote(null, `<span style="color:var(--warn)">⚠ AI 다듬기 못 함 — 원문 그대로 넣습니다 (${esc(er?.message || er)})</span>`); }
    };
    const count = () => { };   // 고른 수는 보이지 않는다(사용자 2026-12-14)
    const fireList = (m, keep) => {
      const sel = keep && Array.isArray(v.p1_pick) ? v.p1_pick : null;
      let last = "";
      return m.items.length ? m.items.map(x => {
        const h = x.sec !== last ? `<div class="row" style="margin-top:4px"><b>${esc(x.sec)}</b><small class="hint">${m.items.filter(y => y.sec === x.sec).length}건</small></div>` : "";
        last = x.sec;
        const on = sel ? sel.includes(x.id) : x.first;
        return h + `<label class="p2i" title="${esc(x.raw.map(l => l.trim()).join("\n"))}"><input type="checkbox" value="${esc(x.id)}"${on ? " checked" : ""}><span style="min-width:0;flex:1"><b>[${esc(x.kind)}] ${esc(x.head)}</b><small>${esc(x.body.replace(/\s*\n\s*/g, " · "))}</small></span><small class="hint" style="flex:none;text-align:right">(인명) ${esc(x.people)}${x.who ? " " + esc(x.who) : ""}<br>(재산) ${esc(x.money)}</small></label>`;
      }).join("") : `<div class="hint">사건 · 사고가 없습니다 — 표에는 '특이사항 없음' 한 줄을 넣습니다</div>`;
    };
    /* 행안부 상자('< 한랭질환 … >' 표) — 고른 것만 2쪽 그 묶음 아래 표로. 처음엔 🤖 AI 가 고르고, 답 전엔 한랭 · 온열 · 경남만(사용자 2026-12-15) */
    const panelOn = (x, keep) => {
      const sel = keep && Array.isArray(v.p2_pick_x) ? v.p2_pick_x : null;
      if (sel) return sel.includes(x.caption);
      if (ai2 && Array.isArray(ai2.panels)) return ai2.panels.includes(x.caption);
      return !!x.auto;
    };
    const panelList = (m, keep) => {
      const xs = m.panels || []; if (!xs.length) return "";
      return `<div class="p2g" data-k="p2_pick_x" style="display:grid;gap:5px"><div class="row" style="margin-top:4px"><b>상자</b><small class="hint">${xs.length}개 · 고른 것만 표로</small><span style="flex:1"></span><small class="hint p2xn"></small></div>
        ${xs.map(x => `<label class="p2i" title="${esc(x.lines.join("\n"))}"><input type="checkbox" value="${esc(x.caption)}"${panelOn(x, keep) ? " checked" : ""}><span style="min-width:0"><b>&lt; ${esc(x.caption)} &gt;</b><small>${esc(x.block)} · ${esc(x.lines.slice(0, 2).join(" · "))}</small></span></label>`).join("")}</div>`;
    };
    /* AI 답이 오면 — 이 파일로 상자를 고른 적이 없을 때만 체크를 AI 대로 */
    const panelAI = () => {
      const g = el("mois")?.querySelector('.p2g[data-k="p2_pick_x"]'); if (!g || !ai2 || !Array.isArray(ai2.panels)) return;
      if (S2.mois.keep && Array.isArray(v.p2_pick_x)) return;
      g.querySelectorAll("input").forEach(i => i.checked = ai2.panels.includes(i.value));
      const n = g.querySelector(".p2xn"); if (n) n.textContent = `🤖 AI가 ${ai2.panels.length}개 고름`;
    };
    const moisList = (m, keep) => {
      const grp = (k, 제목, xs, acc) => {
        const sel = keep && Array.isArray(v[k]) ? v[k] : null;
        return `<div class="p2g" data-k="${k}" style="display:grid;gap:5px"><div class="row" style="margin-top:4px"><b>${esc(제목)}</b><small class="hint">${xs.length}개</small><span style="flex:1"></span>${xs.length ? `<button class="btn sm" data-all="1">모두 체크</button><button class="btn sm" data-all="0">모두 해제</button>` : ""}</div>
          ${xs.length ? xs.map(x => `<label class="p2i" title="${esc(x.lines.map(l => l.trim()).join("\n"))}"><input type="checkbox" value="${esc(x.title)}"${!sel || sel.includes(x.title) ? " checked" : ""}><span style="min-width:0"><b>${esc(x.title.replace(/^○\s*/, ""))}</b><small>${esc(x.lines.slice(acc ? 1 : 0, acc ? 3 : 2).map(l => l.trim()).join(" · "))}</small></span></label>`).join("") : `<div class="hint">없음</div>`}</div>`;
      };
      return grp("p2_pick_b", "③ 대처상황", m.blocks, false) + panelList(m, keep) + grp("p2_pick_a", "국내 주요 사고", m.accidents, true);
    };
    /* 그날 원자료가 아직 없다 — 어제 것은 단추로만(새벽엔 아직 안 올라왔다, 사용자 2026-12-15) */
    const 아직 = (이름, why) => `<b style="color:var(--warn)">${esc(날)} ${이름} 자료 아직 없음</b>${why ? ` <span title="${esc(String(why))}">ⓘ</span>` : ""} · 보통 06시 조금 넘어 올라옵니다 <span class="dlnk dprev" data-q="prev">어제 것 가져오기</span>`;
    const load = (k, p, keep) => track(loadSource(k, p, keep));
    const loadSource = async (k, p, keep) => {
      const s = S2[k], e = el(k); if (!e) return;
      const nm = e.querySelector(".dnm"), sum = e.querySelector(".dsum"), ls = e.querySelector(".dls");
      s.path = p; s.keep = keep; s.m = null; ls.innerHTML = ""; sum.textContent = ""; delete nm.dataset.fp;
      const 이름 = k === "fire" ? "소방" : "행안부";
      if (!p && !s.tried) {                        // 이 PC 에 없으면 홈페이지에서 한 번 받아 본다
        s.tried = true; nm.textContent = `${날} ${이름} 파일을 이 PC 에서 찾지 못해 홈페이지에서 받는 중…`;
        try { p = await P(k === "fire" ? "소방받기" : "행안부받기", ymd) || ""; } catch (er) { nm.textContent = "아직 없음"; sum.innerHTML = 아직(이름, er?.message || er); preview(); return; }
        if (s.path !== "" && s.path !== p) return;
        s.path = p;
      }
      if (!p) { nm.textContent = "아직 없음"; sum.innerHTML = 아직(이름); preview(); return; }
      nm.textContent = "읽는 중…";
      let m; try { m = await P(k === "fire" ? "소방" : "행안부", p); } catch (er) { nm.textContent = "⚠ 읽지 못함 — " + (er?.message || er); preview(); return; }
      if (s.path !== p) return;
      s.m = m;
      const n = m.name || base(p), ok = k === "fire" ? (!m.end || m.end === ymd) : n.startsWith(yy);
      s.wrongDay = !ok;
      nm.innerHTML = `${esc(n)}${ok ? "" : ` <b style="color:var(--warn)">⚠ ${esc(날)} 것이 아닌 듯</b>`}`; nm.title = `${p}\n— 눌러 열기`; nm.dataset.fp = p;
      if (k === "fire") { const ch = String(m.summary || "").replace(/^[(（]|[)）]$/g, "").split(/\s*,\s*/).filter(Boolean).map(x => { const q = x.match(/^(.*?)\s*([\d,]+)$/); return q ? `<span>${esc(q[1])}<b>${esc(q[2])}</b></span>` : `<span>${esc(x)}</span>`; }).join("");
        sum.innerHTML = `<div class="dtot" title="상황처리현황 — *창원 건수 포함"><b>${m.total}건</b><span class="chips">${ch}</span></div>`; ls.innerHTML = fireList(m, keep); if (!keep) ai = []; showAI(false); count();
        if (!ai.length && (!keep || !(Array.isArray(v.p1_pick) && v.p1_pick.length))) runAI(true); }
      else { ls.innerHTML = moisList(m, keep); if (!keep) ai2 = null; if (ai2) aiNote(ai2.changed); else runAI2(); }
      preview();
    };
    if (!window.__TAURI__) {                      // 웹 — 끌어다 놓으면 서버에 올려 그날 것으로
      ov.addEventListener("dragover", e => { e.preventDefault(); box.classList.add("drop"); });
      ov.addEventListener("dragleave", () => box.classList.remove("drop"));
      ov.addEventListener("drop", async e => {
        e.preventDefault(); box.classList.remove("drop");
        for (const f of [...(e.dataTransfer?.files || [])].filter(f => /\.hwpx?$/i.test(f.name))) {
          const k = srcOfName(f.name); if (!el(k)) continue;
          try { const r = await upDaily(k, ymd, f); load(k, r.path, false); } catch (er) { toast(`<b style="color:var(--bad)">올리기 못 함</b> ${esc(er?.message || er)}`, 6000); }
        }
      });
    }
    let un = null;
    window.__TAURI__?.event?.listen?.("tauri://drag-drop", e => {
      box.classList.remove("drop");
      for (const f of (e.payload?.paths || []).filter(x => /\.hwpx?$/i.test(x))) load(/소방/.test(base(f)) ? "fire" : "mois", f, false);
    }).then(u => un = u).catch(() => { });
    let un2 = null; window.__TAURI__?.event?.listen?.("tauri://drag-enter", () => box.classList.add("drop")).then(u => un2 = u).catch(() => { });
    let un3 = null; window.__TAURI__?.event?.listen?.("tauri://drag-leave", () => box.classList.remove("drop")).then(u => un3 = u).catch(() => { });
    const onRz = () => drawWx(); window.addEventListener("resize", onRz);
    /* 떠 있는 스크롤 막대 — 진짜 막대는 0px(칸이 안 좁아짐), 굴릴 때만 얇게 */
    [ov.querySelector(".dls2"), ov.querySelector(".dp")].forEach(sc => {
      const th = document.createElement("i"); th.className = "fthumb"; sc.parentElement.append(th); let tt;
      sc.addEventListener("scroll", () => {
        const vh = sc.clientHeight, sh = sc.scrollHeight; if (sh <= vh + 1) return;
        const hh = Math.max(28, vh * vh / sh); th.style.height = hh + "px"; th.style.top = sc.offsetTop + (vh - hh) * sc.scrollTop / (sh - vh) + "px"; th.style.left = sc.offsetLeft + sc.clientWidth - 8 + "px";
        th.classList.add("on"); clearTimeout(tt); tt = setTimeout(() => th.classList.remove("on"), 900);
      }, { passive: true });
    });
    const close = r => { window.removeEventListener("resize", onRz); clearTimeout(tmr); clearInterval(tick); seq++; urls.forEach(u => u && URL.revokeObjectURL(u)); un?.(); un2?.(); un3?.(); ov.remove(); document.removeEventListener("keydown", esck, true); done(r); };
    const esck = e => { if (e.key === "Escape" && !document.querySelector(".crop-ov .crop-box.dwait")) { e.stopPropagation(); close(false); } };
    document.addEventListener("keydown", esck, true);
    ov.addEventListener("change", e => {
      if (e.target.closest(".dwp, .perp, .dpe, .dwxt")) return;           // 적용 · 확인을 눌러야 반영
      if (e.target.classList.contains("dawc")) { dawOn = e.target.checked; e.target.closest(".dwc").classList.toggle("off", !dawOn); zone("rain"); preview(); return; }
      if (e.target.classList.contains("dskip")) { S2.fire.skip = e.target.checked; el("fire").querySelector(".dls").style.opacity = S2.fire.skip ? .45 : 1; }
      if (e.target.closest("section[data-src=fire]")) zone("fire"); else if (e.target.closest("section[data-src=mois]")) zone("mois");
      count(); preview();
    });
    ov.addEventListener("input", e => { if (e.target.closest(".dwxbox")) preview(); });
    ov.addEventListener("click", async e => {
      if (e.target.closest(".dwxbox .sw2, .dwxbox .tg[data-multi] span")) { setTimeout(preview); return; }   // 켜기 단추는 change 가 안 난다(OPT.wire 가 먼저 뒤집는다)
      if (!e.target.closest(".perp")) ov.querySelectorAll(".perp").forEach(x => x.remove());
      if (!e.target.closest(".dlp")) { const lp = ov.querySelector(".dlp"); if (lp) lp.hidden = true; }
      if (!e.target.closest(".dtpm, .dtp")) { const tm = ov.querySelector(".dtpm"); if (tm) tm.hidden = true; }
      const per = e.target.closest(".per"); if (per) { perPop(per, +per.dataset.ri); return; }
      const rm = e.target.closest(".rm"); if (rm) { R.splice(+rm.dataset.ri, 1); rainBusy(); preview(); return; }
      if (e.target.closest(".dwt .gap")) { wxAll = true; drawWx(); return; }
      if (e.target.closest("[data-q=fold]")) { wxAll = false; drawWx(); return; }
      const wv = e.target.closest("[data-wv]"); if (wv) { const was = WX.mode; WX.view = wv.dataset.wv; if (WX.view !== "diff") WX.mode = WX.view; drawWxText(); if (WX.mode !== was) { P("저장", { wx_pick: WX.mode }).catch(() => { }); zone("wx"); preview(); } return; }
      if (e.target.closest("[data-q=wxai]")) { e.preventDefault(); wxAI(false); return; }
      if (e.target.closest("[data-q=wxp]")) { const pe = ov.querySelector(".dpe"); pe.hidden = !pe.hidden; e.target.closest("[data-q]").classList.toggle("act", !pe.hidden); if (!pe.hidden) { pe.querySelector("textarea").value = WX.prompt; wxLessons(pe, P); } return; }
      if (e.target.closest("[data-q=wxp0]")) { e.preventDefault(); ov.querySelector(".dpt2").value = PROMPT0; return; }
      if (e.target.closest("[data-q=wxpx]")) { ov.querySelector(".dpe").hidden = true; ov.querySelector("[data-q=wxp]").classList.remove("act"); return; }
      if (e.target.closest("[data-q=wxps]")) {
        WX.prompt = ov.querySelector(".dpt2").value.trim() || PROMPT0; ov.querySelector(".dpe").hidden = true; ov.querySelector("[data-q=wxp]").classList.remove("act");
        P("저장", { wx_prompt: WX.prompt === PROMPT0 ? "" : WX.prompt }).catch(() => { }); wxAI(false); return;
      }
      if (e.target.closest("[data-q=dawe]")) { dawEd = !dawEd; drawWx(); return; }
      const dsb = e.target.closest("[data-dsrc]"); if (dsb) { dsb.parentElement.querySelectorAll("b").forEach(x => x.classList.toggle("on", x === dsb)); return; }
      if (e.target.closest("[data-q=dawok]")) {              // 기상 옵션의 같은 칸을 바꾸고 다시 받는다
        if (!wxEl) return;
        const p = e.target.closest(".dwp"), src = p.querySelector("[data-dsrc].on")?.dataset.dsrc || "kma";
        const r = wxEl.querySelector(`[data-k="daw_src"][value="${src}"]`); if (r) { r.checked = true; r.dispatchEvent(new Event("change", { bubbles: true })); }
        OPT.set(wxEl, "daw_per_sigun", p.querySelector(".dwn1").value); OPT.set(wxEl, "daw_total", p.querySelector(".dwn2").value);
        dawEd = false; rainBusy(); preview(); return;
      }
      if (e.target.closest("[data-q=addr]")) { let n = 3; while (R.includes(n)) n++; R.push(R.length ? n : 1); rainBusy(); preview(); return; }
      if (e.target.closest("[data-q=pg]")) { PG = PG === 1 ? 2 : 1; showPage(); ov.querySelector(".dls2").scrollTop = 0; ov.querySelector(".dp").scrollTop = 0; return; }
      if (e.target.closest("[data-q=wxopt]")) { const o = ov.querySelector(".dwxo"); o.hidden = !o.hidden; e.target.closest("[data-q]").classList.toggle("act", !o.hidden); return; }
      if (e.target.closest("[data-q=src]")) {              // 강수량 자료 스방 ⇄ 기상청 — 기상 옵션의 같은 칸을 바꾼다
        if (!wxEl) return;
        if (window.BJ === false && srcNow() !== "bangjae") { toast("이 PC 는 스방에 닿지 않습니다 — 행망 PC 에서 스방을 쓸 수 있습니다", 5000); }
        const to = srcNow() === "bangjae" ? "kma" : "bangjae", r = wxEl.querySelector(`[data-k="daily_rain_src"][value="${to}"]`);
        if (r) { r.checked = true; r.dispatchEvent(new Event("change", { bubbles: true })); }
        rainBusy(); preview(); return;
      }
      const pv0 = e.target.closest("[data-q=prev]");
      if (pv0) {                                          // 어제 원자료 — 이 PC 에서 찾고, 없으면 홈페이지
        e.preventDefault(); e.stopPropagation();
        const k = pv0.closest("section[data-src]")?.dataset.src; if (!k || !S2[k]) return;
        const d0 = new Date(+t.slice(0, 4), M - 1, D - 1), z = n => String(n).padStart(2, "0"), y = `${d0.getFullYear()}${z(d0.getMonth() + 1)}${z(d0.getDate())}`;
        const nm = el(k).querySelector(".dnm"); nm.textContent = "어제 것 찾는 중…";
        let f = ""; try { f = await P(k === "fire" ? "소방찾기" : "행안부찾기", y) || ""; } catch { }
        if (!f) try { f = await P(k === "fire" ? "소방받기" : "행안부받기", y) || ""; } catch (er) { nm.innerHTML = `<b style="color:var(--warn)">어제 것도 못 받음</b> ${esc(er?.message || er)}`; return; }
        if (f) load(k, f, false); else nm.innerHTML = `<b style="color:var(--warn)">어제 것도 없음</b>`;
        return;
      }
      const nmA = e.target.closest(".dnm"); if (nmA) { e.preventDefault(); if (nmA.dataset.fp) Promise.resolve(API.open_file(nmA.dataset.fp)).then(ok => { if (ok === false) toast(`<b style="color:var(--bad)">파일을 못 열었습니다</b> ${esc(nmA.dataset.fp)}`, 5000); }); return; }
      const uA = e.target.closest(".dbx [data-url]"); if (uA) { e.preventDefault(); Promise.resolve(API.open_url(uA.dataset.url)).then(ok => { if (ok == null) window.open(uA.dataset.url, "_blank"); else if (ok === false) toast("기상청 페이지를 못 열었습니다", 4000); }); return; }
      if (e.target.closest("[data-q=wxnew]")) {   // 스방 06시 자료는 06:20쯤 — 그 전이면 알려만 주고 받는다
        const n = new Date(); if (n.getHours() === 6 && n.getMinutes() < 20 && dailyT().slice(0, 8) === baseT().slice(0, 8)) toast("스방 06시 자료는 06:20쯤 올라옵니다 — 지금은 기상청 값이 들어갈 수 있습니다", 5000);
        wantFresh = true; rainBusy(); preview(); return;
      }
      if (e.target.closest("[data-q=tmp]")) {   // 임시저장 — 창은 닫지 않는다(다시 열면 이 보고일 것으로 이어서)
        try { if (wxEl) await P("저장", wxOpts()); await P("저장", values()); toast("<b>✓</b> 임시저장했습니다 — 다시 열면 이어서 합니다", 3000); }
        catch (er) { toast(`<b style="color:var(--bad)">저장 못 함</b> ${esc(er.message || er)}`, 6000); }
        return;
      }
      const all = e.target.closest("[data-all]");
      if (all) { all.closest(".p2g").querySelectorAll("input").forEach(i => i.checked = all.dataset.all === "1"); preview(); return; }
      const b = e.target.closest("[data-q]"), q = b?.dataset.q; if (!q) return;
      if (q === "x") return close(false);
      if (q === "tpl") return tplMenu(b);
      const k = b.dataset.s;
      if (q === "pick" && !window.__TAURI__) {        // 웹 — 이 PC 파일을 서버에 올려 그날 것으로
        const f = await pickLocal(); if (!f) return;
        const nm = el(k).querySelector(".dnm"); nm.textContent = "올리는 중…";
        try { const r = await upDaily(k, ymd, f); load(k, r.path, false); } catch (er) { nm.textContent = "⚠ 올리기 못 함 — " + (er?.message || er); }
        return;
      }
      if (q === "pick") { const f = await API.pick_file(S2[k].path.replace(/[\\/][^\\/]*$/, ""), ["한글 (*.hwpx;*.hwp)"]); if (f) load(k, f, false); return; }
      if (q === "get") { S2[k].tried = false; load(k, "", false); return; }
      if (q === "ai") { if (!S2.fire.path) { toast("소방 파일을 먼저 고르세요", 4000); return; } runAI(false); return; }
      if (q !== "ok" || b.disabled) return;
      b.disabled = true;
      b.textContent = "저장 중…";
      try {
        const at = window.__TAURI__ ? baseT() : true;
        const selected = { ...wxOpts(), ...values() };
        // 원자료를 읽는 중인 빈 체크 목록은 사용자가 전부 해제한 것이 아니다.
        for (const [src, keys] of [
          [S2.fire, ["p1_pick", "p1_ai"]],
          [S2.mois, ["p2_pick_b", "p2_pick_a", "p2_pick_x", "p2_ai"]],
        ]) {
          if (src.m) continue;
          for (const key of keys) selected[key] = src.keep ? v[key] ?? null : null;
        }
        const warnings = sourceWarnings();
        await P("저장", selected);
        if (!ov.isConnected) return;
        close(at);
        if (LIVEP && warnings.length) toast(esc(warnings.join(" ")) + " 완성된 보고서에서 확인하세요.", 7000);
      } catch (er) {
        b.disabled = false;
        b.textContent = "만들기";
        toast(`<b style="color:var(--bad)">저장 못 함</b> ${esc(er.message || er)}`, 6000);
      }
    });
    if (S2.fire.skip) el("fire").querySelector(".dls").style.opacity = .45;
    count(); showPage();
    if (LIVEP) drawerPanel("daily", ov.querySelector(".dwxbox")).then(() => {
      wxEl = ov.querySelector(".dwxbox .set-in");
      wxEl?.querySelectorAll("[data-dpick]").forEach(b => b.closest(".card2")?.remove());
      const dw = wxEl?.querySelector('[data-sum="daw"]')?.closest("details"); if (dw) dw.hidden = true;   // 표의 다우지점 [수정]이 같은 칸을 고친다
    }).finally(() => { wxReady = true; preview(); });   // 기상 옵션 값이 갖춰진 뒤 실시간 첫 받기(그 전 값으로 한 번 받고 또 받지 않게)
    track((async () => {
      if (!S2.fire.path) try { S2.fire.path = await P("소방찾기", ymd) || ""; } catch { }
      if (p2on && !S2.mois.path) try { S2.mois.path = await P("행안부찾기", ymd) || ""; } catch { }
      load("fire", S2.fire.path, S2.fire.keep);
      if (p2on) load("mois", S2.mois.path, S2.mois.keep);
      preview();
    })());
  });
}
window.dailyPick = () => window.__TAURI__ ? make("daily") : dailyDlg(true);

/* 기상상황보고 — 실시간 창(일일상황보고 창과 같은 꼴 dv3, 사용자 2026-12-15 "기상상황보고 실시간 창 앱에 적용").
   왼쪽: 기상청 발표 시각 · 17시 발표 대기 띠 · 기상상황(현황 · 오늘 · 내일 · 모레 · 강수량 — 원문 / ✨ 다듬은 글 / 비교, 손으로 고침) · 기상 옵션 판
   오른쪽: 실시간 미리보기(opt_weather 실시간 — 받은 자료는 그대로, 옵션 · 글만 바뀌면 다시 그리기). PC 만 */
async function weatherDlg() {
  const P = (fn, ...a) => API.p("opt_weather", fn, a).then(r => { if (!r?.ok) throw new Error(r?.err || "실패"); return r.v; });
  let v = {}; try { v = (await P("읽기"))?.v || {}; } catch { }
  const t = baseT(), ymd = t.slice(0, 8), M = +t.slice(4, 6), D = +t.slice(6, 8), HH = t.slice(8, 10);
  const 요일 = "일월화수목금토"[new Date(+t.slice(0, 4), M - 1, D).getDay()];
  const dayL = n => { const x = new Date(+t.slice(0, 4), M - 1, D + n); return `${x.getMonth() + 1}.${x.getDate()}.`; };
  const PROMPT0 = WX_PROMPT0;
  const K = ["now", "d1", "d2", "d3", "prc"];
  const mineDay = v.wxw_day === ymd;
  const WX = { mode: v.wxw_pick === "ai" ? "ai" : "raw", view: v.wxw_pick === "ai" ? "ai" : "raw", prompt: wxPrompt(v.wx_prompt), ran: false, busy: false };
  K.forEach(k => WX[k] = mineDay ? v["wxw_" + k] || "" : "");
  WX.src = mineDay && v.wxw_src && typeof v.wxw_src === "object" ? v.wxw_src : {};   // 다듬을 때의 원문 — 지금 원문과 다르면 버린다
  return new Promise(done => {
    const ov = document.createElement("div"); ov.className = "crop-ov";
    ov.innerHTML = `<div class="crop-box ddlg dv3 dwr" role="dialog" aria-label="기상상황보고 ${M}. ${D}.">
      <div class="dl"><div class="dls2">
        <div class="dtb"><h2 class="dtt">기상상황보고<span>${M}. ${D}.(${요일}) ${esc(HH)}시</span></h2><div class="dbw"><span class="dbs">기상청 발표 시각</span><div class="dbx"></div></div></div>
        <div class="dwait" hidden></div>
        <section data-src="wx" data-hl="wx"><h3 class="dh">☁️ 기상<span class="dhb"><span class="dwxst"></span><button class="dupd" data-q="wxnew" title="기상청 자료(특보 · 예보 · 관측)를 새로 받습니다"><i>↻</i>새로 받기</button></span></h3>
          <div class="dcard dwxs"><div class="dch"><b>기상상황</b><span style="flex:1"></span><span class="dseg dwv"><b data-wv="raw" class="on">원문</b><b data-wv="ai">✨ 다듬은 글</b><b data-wv="diff">비교</b></span><button class="dib sm" data-q="wxp" title="다듬기 프롬프트">⚙</button></div>
            <div class="dpe" hidden><div class="hint" style="margin-bottom:6px">기상 글을 AI가 다듬을 때 따르는 말 — 설정에 저장됩니다(일일상황보고와 함께 씀)</div><textarea class="dpt2" spellcheck="false"></textarea>
              <div class="row" style="margin-top:8px"><a href="#" class="dlnk" data-q="wxp0">기본값으로</a><span style="flex:1"></span><button class="btn sm" data-q="wxpx">닫기</button><button class="btn sm pri" data-q="wxps">저장하고 다시 다듬기</button></div></div>
            <div class="dwxt"><div class="hint" style="padding:6px 4px">자료 받는 중…</div></div><div class="dwz"><span><i class="spin"></i>AI가 다듬는 중</span></div></div>
          <h3 class="dh" style="margin-top:14px">⚙ 보고서 옵션</h3>
          <div class="dwxo"><div class="dwxbox"></div></div></section>
      </div></div>
      <div class="dr"><div class="dp"><div class="dpp"></div></div>
        <div class="dfl dfab"><button class="btn" data-q="tmp" title="옵션 · 다듬은 글을 저장해 두고 창은 그대로">임시저장</button><button class="btn pri" data-q="ok">만들기</button></div>
        <button class="dx" data-q="x" title="닫기(Esc) — 만들지 않고 창을 닫습니다">✕</button>
        <div class="dload" hidden><i>✨</i><span></span></div>
        <button class="dtp" data-q="tpl" title="서식(템플릿) 파일을 한글로 열어 직접 고칩니다">서식 변경</button>
        <div class="dtpm" hidden></div>
      </div></div>`;
    document.body.append(ov);
    const review = liveReview(ov, () => { wantFresh = true; preview(); });
    const pv = ov.querySelector(".dpp");
    let wxEl = null, wxReady = false, lastR = null, busy = false, again = false, wantFresh = false, tmr = 0, tick = 0, svgs = [], gotWx = false, waitT = 0, tplBack = false;
    const wxOpts = () => wxEl && window.OPT ? OPT.read(wxEl) : {};
    const wxVals = () => { const o = { wxw_pick: WX.mode, wxw_day: ymd, wxw_src: WX.src }; K.forEach(k => o["wxw_" + k] = WX[k]); return o; };
    const close = ok => { ov.querySelectorAll(".dpg img").forEach(img => URL.revokeObjectURL(img.src)); clearTimeout(tmr); clearInterval(tick); clearTimeout(waitT); window.removeEventListener("focus", onFocus); document.removeEventListener("keydown", onKey); ov.remove(); done(ok); };
    const onKey = e => { if (e.key === "Escape" && !ov.querySelector(".dtpm:not([hidden])")) close(false); };
    document.addEventListener("keydown", onKey);
    const aiSay = s => { const d = ov.querySelector(".dload"); if (!s) { d.hidden = true; return; } d.querySelector("span").textContent = s; d.hidden = false; };
    /* 발표 시각 칸 · 17시 대기 띠 */
    const URLS = { 개황: "https://www.weather.go.kr/w/weather/forecast/short-term.do", 단기: "https://www.weather.go.kr/w/weather/forecast/short-term.do", 중기: "https://www.weather.go.kr/w/weather/forecast/mid-term.do", 특보: "https://www.weather.go.kr/w/weather/warning/status.do" };
    const showBasis = r => {
      lastR = r;
      const find = re => (r.basis || []).find(x => re.test(x.name || ""));
      const hr = re => +((find(re)?.at || "").match(/(\d{1,2})시/) || [])[1];
      ov.querySelector(".dbx").innerHTML = [["개황", /기상개황|통보문/], ["단기", /단기예보/], ["중기", /중기/], ["특보", /특보/]].map(([k, re]) => {
        const x = find(re), h = (x?.at || "").match(/(\d{1,2})시/);
        return `<a href="#" data-url="${URLS[k]}" title="${esc(x ? `${x.name} ${x.at}` : `${k} 못 받음`)} — 기상청에서 보기"><i>${k}</i><b${h ? "" : ' class="no"'}>${h ? h[1].padStart(2, "0") : "—"}<small>${h ? "시" : ""}</small></b></a>`;
      }).join("");
      const warn = (r.log || []).filter(l => /^(⚠|📢)/.test(l)), st = ov.querySelector(".dwxst");
      st.textContent = warn.length ? `알림 ${warn.length}` : (r.when ? `${r.when} 조회` : ""); st.title = (r.log || []).join("\n"); st.classList.toggle("warn", !!warn.length);
      // 17시 보고인데 단기예보가 아직 17시 발표 전 — 띠로 알리고 2분마다 다시 받는다
      const w = ov.querySelector(".dwait"), dan = hr(/단기예보/), now = new Date();
      const today = ymd === `${now.getFullYear()}${String(now.getMonth() + 1).padStart(2, "0")}${String(now.getDate()).padStart(2, "0")}`;
      clearTimeout(waitT);
      if (+HH >= 17 && today && dan && dan < 17) {
        w.innerHTML = `⏳ 단기예보 <b>17시</b> 발표를 기다리는 중 — 보통 <b>17:10</b>쯤 · 지금은 ${String(dan).padStart(2, "0")}시 발표로 그렸습니다 <a href="#" class="dlnk" data-q="wxnew">↻ 지금 다시 받기</a>`;
        w.hidden = false; waitT = setTimeout(() => { wantFresh = true; preview(); }, 120000);
      } else w.hidden = true;
      if (K.some(k => WX[k] && (WX.src[k] || "").trim() !== (r.wxtext?.[k] || "").trim())) { K.forEach(k => WX[k] = ""); WX.src = {}; WX.ran = false; WX.previous = null; }   // 새 발표 — 옛 원문을 다듬은 글은 버린다
      drawWxText();
      if (!WX.ran && !K.some(k => WX[k]) && WX.mode === "ai" && (r.wxtext?.now || r.wxtext?.d1)) wxAI(true);   // 그날 다듬은 글이 없으면 한 번 저절로
    };
    /* 기상상황 — 원문 · ✨ 다듬은 글 · 비교 */
    const sup = h => h.replace(/\((\d{1,2}~\d{1,2}시?)\)/g, "<sup>($1)</sup>");
    const diffH = (a, b) => {
      const x = a.split(/(\s+)/), y = b.split(/(\s+)/), n = x.length, m = y.length;
      const L = Array.from({ length: n + 1 }, () => new Uint16Array(m + 1));
      for (let i = n - 1; i >= 0; i--) for (let j = m - 1; j >= 0; j--) L[i][j] = x[i] === y[j] ? L[i + 1][j + 1] + 1 : Math.max(L[i + 1][j], L[i][j + 1]);
      let i = 0, j = 0, o = "";
      while (i < n && j < m) { if (x[i] === y[j]) { o += esc(x[i]); i++; j++; } else if (L[i + 1][j] >= L[i][j + 1]) { if (x[i].trim()) o += `<del>${esc(x[i])}</del>`; else o += x[i]; i++; } else { if (y[j].trim()) o += `<ins>${esc(y[j])}</ins>`; else o += y[j]; j++; } }
      while (i < n) { if (x[i].trim()) o += `<del>${esc(x[i])}</del>`; i++; } while (j < m) { if (y[j].trim()) o += `<ins>${esc(y[j])}</ins>`; j++; }
      return o;
    };
    const wxRaw = k => lastR?.wxtext?.[k] || "", wxMine = k => WX[k] || lastR?.wxtext?.[k + "_rule"] || wxRaw(k);
    const NAME = { now: "현황", d1: `오늘 ${dayL(0)}`, d2: `내일 ${dayL(1)}`, d3: `모레 ${dayL(2)}`, prc: "강수량" };
    const drawWxText = () => {
      const b = ov.querySelector(".dwxt"); if (!lastR?.wxtext) return;
      ov.querySelectorAll(".dwv b").forEach(x => x.classList.toggle("on", x.dataset.wv === WX.view));
      const row = k => {
        const raw = wxRaw(k); if (!raw) return "";
        const body = WX.view === "raw" ? esc(raw) : WX.view === "diff" ? diffH(raw, wxMine(k)) : esc(wxMine(k));
        return `<div class="wl"><em>${NAME[k]}</em><div class="tx" data-k="${k}"${WX.view === "ai" ? ' contenteditable="true" spellcheck="false"' : ""}>${sup(body).replace(/\n/g, "<br>")}</div></div>`;
      };
      const ch = K.filter(k => wxRaw(k) && wxRaw(k) !== wxMine(k)).length;
      b.innerHTML = K.map(row).join("") + (WX.view === "ai" ? `<p class="dwn">${K.some(k => WX[k]) ? "✨ AI가 다듬은 글" : "규칙으로 다듬은 글"}${ch ? "" : " · 바뀐 곳 없음"} · 글을 눌러 바로 고칠 수 있습니다<a href="#" class="dlnk" data-q="wxai">✨ 다시 다듬기</a></p>${wxAskH(WX)}` : WX.view === "raw" ? `<p class="dwn">원문 그대로 넣습니다</p>` : "");
      wxAskBind(b, (s, share) => wxAI(false, s, share), WX, () => {
        drawWxText(); preview();
        P("저장", wxVals()).catch(er => toast("복원한 글 저장 실패 · " + esc(er.message), 5000));
      });
      b.querySelectorAll("[contenteditable]").forEach(d => d.onblur = () => {
        const s = d.innerText.replace(/ /g, " ").trim(); if (s === wxMine(d.dataset.k)) return;
        WX[d.dataset.k] = s; WX.src = Object.fromEntries(K.map(k => [k, wxRaw(k)])); P("저장", wxVals()).catch(() => { }); preview();
      });
    };
    const track = p => review ? review.wait(p) : p;
    const wxAI = (auto, ask, share) => track(doWxAI(auto, ask, share));
    const doWxAI = async (auto, ask, share = false) => {
      if (WX.busy || !lastR?.wxtext) return;
      const texts = {}; K.forEach(k => { const s = wxRaw(k); if (s) texts[k] = s; }); if (!Object.keys(texts).length) return;
      WX.busy = true; WX.ran = true; ov.querySelector(".dwxs").classList.add("busy"); aiSay(ask ? "AI가 말씀대로 고치는 중" : "AI가 기상 글 다듬는 중");
      try {
        const r = await P("기상다듬기", { texts, prompt: WX.prompt, ...(ask ? { ask, share, prev: Object.fromEntries(Object.keys(texts).map(k => [k, wxMine(k)])) } : {}) });
        if (r?.ok === false) throw new Error(r.error || "서버 AI 실패");
        if (!ov.isConnected || Object.entries(texts).some(([k, text]) => wxRaw(k) !== text)) return;
        WX.previous = auto ? null : { src: WX.src, ...Object.fromEntries(Object.keys(texts).map(k => [k, WX[k]])) };
        if (ask) { WX.askDraft = ""; toast(r.saved ? "<b>✓</b> 고쳤습니다 — 이 말은 서버에 쌓여 다음 다듬기부터 모든 PC가 씁니다(⚙에서 보고 지우기)" : share ? "고쳤지만 공통 지시를 저장하지 못했습니다" : "이번 요청에만 적용했습니다", 6000); }
        K.forEach(k => WX[k] = String(r.texts?.[k] || "").trim()); WX.src = texts;
        WX.mode = "ai"; WX.view = "ai";
        P("저장", wxVals()).catch(() => { });
        preview();
      } catch (er) { if (!auto) toast(`<b style="color:var(--bad)">AI 다듬기 못 함</b> ${esc(er?.message || er)} — 규칙으로 다듬은 글을 넣습니다`, 7000); }
      finally { WX.busy = false; ov.querySelector(".dwxs").classList.remove("busy"); aiSay(null); drawWxText(); }
    };
    /* 미리보기 — 쪽 그림(바뀐 쪽만 바꿔 끼운다) */
    const draw = async (r, rev) => {
      const pages = r.pages || [];
      const els = [...pv.querySelectorAll(".dpg")];
      for (let i = 0; i < pages.length; i++) {
        if (svgs[i] === pages[i] && els[i]) continue;
        const u = URL.createObjectURL(new Blob([pages[i]], { type: "image/svg+xml" })), m = new Image(); m.src = u; m.alt = `${i + 1}쪽 미리보기`;
        await m.decode().catch(() => { });
        if (!review.valid(rev)) { URL.revokeObjectURL(u); return; }
        let el = els[i]; if (!el) { el = document.createElement("div"); el.className = "dpg"; el.innerHTML = `<span class="dpgb">${i + 1}쪽</span>`; pv.append(el); }
        const old = el.querySelector("img"); if (old) { URL.revokeObjectURL(old.src); old.replaceWith(m); } else el.prepend(m);
        if (i === 0) markEditedLine(el, svgs[i], pages[i]);
        svgs[i] = pages[i];
      }
      els.slice(pages.length).forEach(e => { URL.revokeObjectURL(e.querySelector("img")?.src || ""); e.remove(); });
      svgs.length = pages.length;
    };
    const preview = () => {
      if (!ov.isConnected) return;
      const rev = review?.start();
      clearTimeout(tmr);
      tmr = setTimeout(async () => {
        if (busy || !wxReady) { again = true; return; }
        const fresh = wantFresh || !gotWx; wantFresh = false; busy = true;
        clearInterval(tick);
        if (fresh) {
          const t0 = Date.now(), say = () => aiSay(`기상청 자료 가져오는 중 · ${Math.round((Date.now() - t0) / 1000)}초`); say(); tick = setInterval(say, 1000);
          // 미리보기 자리에도 — 처음엔 빈 자리에 카드, 다시 받을 때는 쪽 위에 막(사용자 2026-12-15)
          const pg = pv.querySelector(".dpg");
          if (!pg) pv.innerHTML = `<div class="dwload"><i>✨</i><b>기상청 자료 가져오는 중</b><small>특보 · 예보 · 관측을 받아 보고서를 그립니다</small></div>`;
          else if (!pg.querySelector(".dz")) { const z = document.createElement("div"); z.className = "dz on ai"; z.style.top = "0"; z.style.height = "100%"; z.innerHTML = `<span><i>✨</i>기상청 자료 가져오는 중</span>`; pg.append(z); }
        }
        else aiSay(svgs.length ? "다시 그리는 중" : "미리보기 그리는 중");
        let r = null, err = null;
        try { r = await P("실시간", { ...wxOpts(), ...wxVals() }, t, fresh); } catch (e) { err = e; }
        busy = false; clearInterval(tick); aiSay(null);
        if (!err && review.valid(rev)) { gotWx = true; showBasis(r); pv.querySelector(".dwload")?.remove(); await draw(r, rev); }
        pv.querySelectorAll(".dz").forEach(z => z.remove());
        await review?.finish(rev, r, err);
        if (again) { again = false; preview(); }
      }, 300);
    };
    /* 서식 변경 */
    const tplMenu = async () => {
      const m = ov.querySelector(".dtpm");
      if (!m.hidden) { m.hidden = true; return; }
      const ts = await Promise.resolve(API.templates("weather")).catch(() => []) || [], tp = ts.find(x => x.now) || ts[0];   // 이 창은 늘 기상상황보고 서식
      m.innerHTML = !tp ? `<div class="hint">서식 정보를 못 읽었습니다</div>`
        : `<button data-tq="open"><b>한글로 열어 고치기</b><small>${tp.custom ? "내 서식 · " : "실린 서식을 내 서식에 베껴서 · "}${esc(tp.name)}</small></button>${tp.custom ? `<button data-tq="reset"><b>원래 서식으로 되돌리기</b><small>고친 것은 지난 서식 폴더로</small></button>` : ""}<button data-tq="redo"><b>미리보기 다시 그리기</b><small>한글에서 저장한 뒤</small></button>`;
      m.hidden = false;
      m.onclick = async e => {
        e.stopPropagation();
        const a = e.target.closest("[data-tq]")?.dataset.tq; if (!a) return;
        m.hidden = true;
        if (a === "open") { tplBack = true; await openTpl(tp.path); return; }
        if (a === "redo") { preview(); return; }
        if (a === "reset") { const r = await API.reset_template("weather").catch(e => ({ ok: false, err: e.message })); toast(r?.ok ? "<b>✓</b> 원래 서식으로 되돌렸습니다" : `<b style="color:var(--bad)">되돌리지 못함</b> ${esc(r?.err || "")}`, 5000); }
        preview();
      };
    };
    const onFocus = () => { if (tplBack && ov.isConnected) { tplBack = false; preview(); } };
    window.addEventListener("focus", onFocus);
    ov.addEventListener("click", async e => {
      if (!e.target.closest(".dtpm, .dtp")) ov.querySelector(".dtpm").hidden = true;
      const u = e.target.closest(".dbx [data-url]"); if (u) { e.preventDefault(); Promise.resolve(API.open_url(u.dataset.url)).then(ok => { if (ok == null) window.open(u.dataset.url, "_blank"); }); return; }
      const wv = e.target.closest("[data-wv]"); if (wv) { WX.view = wv.dataset.wv; if (wv.dataset.wv !== "diff") WX.mode = wv.dataset.wv; drawWxText(); P("저장", wxVals()).catch(() => { }); preview(); return; }
      const b = e.target.closest("[data-q]"), q = b?.dataset.q; if (!q) return;
      if (b.tagName === "A") e.preventDefault();
      if (q === "x") { window.removeEventListener("focus", onFocus); return close(false); }
      if (q === "tpl") return tplMenu();
      if (q === "wxnew") { wantFresh = true; preview(); return; }
      if (q === "wxai") { wxAI(false); return; }
      if (q === "wxp") { const pe = ov.querySelector(".dpe"); pe.hidden = !pe.hidden; pe.querySelector("textarea").value = WX.prompt; if (!pe.hidden) wxLessons(pe, P); return; }
      if (q === "wxpx") { ov.querySelector(".dpe").hidden = true; return; }
      if (q === "wxp0") { ov.querySelector(".dpt2").value = PROMPT0; return; }
      if (q === "wxps") { WX.prompt = ov.querySelector(".dpt2").value.trim() || PROMPT0; ov.querySelector(".dpe").hidden = true; P("저장", { wx_prompt: WX.prompt === PROMPT0 ? "" : WX.prompt }).catch(() => { }); wxAI(false); return; }
      if (q === "ok") {
        const result = await review.save(() => P("저장", { ...wxOpts(), ...wxVals() }));
        if (result) close(result);
        return;
      }
      if (q === "tmp") {
        try { await P("저장", { ...wxOpts(), ...wxVals() }); } catch (er) { toast(`<b style="color:var(--bad)">저장 못 함</b> ${esc(er.message || er)}`, 6000); return; }
        toast("<b>✓</b> 임시저장했습니다 — 다시 열면 이어서 합니다", 3000);
      }
    });
    drawerPanel("weather", ov.querySelector(".dwxbox")).then(() => {
      wxEl = ov.querySelector(".dwxbox .set-in");
      ["input", "change"].forEach(ev => wxEl?.addEventListener(ev, () => preview()));
    }).finally(() => { wxReady = true; preview(); });
  });
}
window.weatherDlg = weatherDlg;

/* 카톡보고 — 실시간 창(기상상황보고 창과 같은 꼴, 사용자 2026-12-15 "보고서 레이아웃도 일일상황보고처럼 문구 다듬는 걸로").
   왼쪽: 기상 글(종합 · 전망 · 예상 강수 — 원문 / ✨ 다듬은 글 / 비교, 손으로 고침) · 카톡 옵션 판
   오른쪽: 실시간 미리보기(카톡 글 · 그림 — 받은 자료는 그대로, 옵션 · 글만 바뀌면 다시 그리기). PC 만 */
async function kakaoDlg() {
  const P = (fn, ...a) => API.p("opt_kakao", fn, a).then(r => { if (!r?.ok) throw new Error(r?.err || "실패"); return r.v; });
  let v = {}; try { v = (await P("읽기"))?.v || {}; } catch { }
  const t = baseT(), ymd = t.slice(0, 8), M = +t.slice(4, 6), D = +t.slice(6, 8), HH = t.slice(8, 10);
  const 요일 = "일월화수목금토"[new Date(+t.slice(0, 4), M - 1, D).getDay()];
  const PROMPT0 = WX_PROMPT0;
  const K = ["now", "d1", "prc"];
  const mineDay = v.kkw_day === ymd;
  const WX = { mode: v.kkw_pick === "ai" ? "ai" : "raw", view: v.kkw_pick === "ai" ? "ai" : "raw", prompt: wxPrompt(v.wx_prompt), ran: false, busy: false };
  K.forEach(k => WX[k] = mineDay ? v["kkw_" + k] || "" : "");
  WX.src = mineDay && v.kkw_src && typeof v.kkw_src === "object" ? v.kkw_src : {};
  return new Promise(done => {
    const ov = document.createElement("div"); ov.className = "crop-ov";
    ov.innerHTML = `<div class="crop-box ddlg dv3 dwr dkk" role="dialog" aria-label="카톡보고 ${M}. ${D}.">
      <div class="dl"><div class="dls2">
        <div class="dtb"><h2 class="dtt">카톡보고<span>${M}. ${D}.(${요일}) ${esc(HH)}시</span></h2><div class="dbw"><span class="dbs">기상청 발표 시각</span><div class="dbx"></div></div></div>
        <div class="dwait kkwait" hidden></div>
        <section data-src="wx" data-hl="wx"><h3 class="dh">☁️ 기상<span class="dhb"><span class="dwxst"></span><button class="dupd" data-q="wxnew" title="기상청 자료(특보 · 통보문 · 관측)를 새로 받습니다"><i>↻</i>새로 받기</button></span></h3>
          <div class="dcard dwxs"><div class="dch"><b>기상 현황 및 전망</b><span style="flex:1"></span><span class="dseg dwv"><b data-wv="raw" class="on">원문</b><b data-wv="ai">✨ 다듬은 글</b><b data-wv="diff">비교</b></span><button class="dib sm" data-q="wxp" title="다듬기 프롬프트">⚙</button></div>
            <div class="dpe" hidden><div class="hint" style="margin-bottom:6px">기상 글을 AI가 다듬을 때 따르는 말 — 설정에 저장됩니다(일일 · 기상상황보고와 함께 씀)</div><textarea class="dpt2" spellcheck="false"></textarea>
              <div class="row" style="margin-top:8px"><a href="#" class="dlnk" data-q="wxp0">기본값으로</a><span style="flex:1"></span><button class="btn sm" data-q="wxpx">닫기</button><button class="btn sm pri" data-q="wxps">저장하고 다시 다듬기</button></div></div>
            <div class="dwxt"><div class="hint" style="padding:6px 4px">자료 받는 중…</div></div><div class="dwz"><span><i class="spin"></i>AI가 다듬는 중</span></div></div>
          <h3 class="dh" style="margin-top:14px">⚙ 보고서 옵션</h3>
          <div class="dwxo"><div class="dwxbox"></div></div></section>
      </div></div>
      <div class="dr"><div class="dp"><div class="dpp kkp"></div></div>
        <div class="dfl dfab"><button class="btn" data-q="tmp" title="옵션 · 다듬은 글을 저장해 두고 창은 그대로">임시저장</button><button class="btn pri" data-q="ok">만들기</button></div>
        <button class="dx" data-q="x" title="닫기(Esc) — 만들지 않고 창을 닫습니다">✕</button>
        <div class="dload" hidden><i>✨</i><span></span></div>
      </div></div>`;
    document.body.append(ov);
    const review = liveReview(ov, () => { wantFresh = true; preview(); });
    const pv = ov.querySelector(".dpp");
    let wxEl = null, wxReady = false, lastR = null, busy = false, again = false, wantFresh = false, tmr = 0, tick = 0, gotWx = false, pngU = "";
    const wxOpts = () => wxEl && window.OPT ? OPT.read(wxEl) : {};
    const wxVals = () => { const o = { kkw_pick: WX.mode, kkw_day: ymd, kkw_src: WX.src }; K.forEach(k => o["kkw_" + k] = WX[k]); return o; };
    const close = ok => { ov.querySelectorAll(".dpg img").forEach(img => URL.revokeObjectURL(img.src)); clearTimeout(tmr); clearInterval(tick); clearTimeout(waitK); if (pngU) URL.revokeObjectURL(pngU); document.removeEventListener("keydown", onKey); ov.remove(); done(ok); };
    const onKey = e => { if (e.key === "Escape") close(false); };
    document.addEventListener("keydown", onKey);
    const aiSay = s => { const d = ov.querySelector(".dload"); if (!s) { d.hidden = true; return; } d.querySelector("span").textContent = s; d.hidden = false; };
    const diffH = (a, b) => {
      const x = a.split(/(\s+)/), y = b.split(/(\s+)/), n = x.length, m = y.length;
      const L = Array.from({ length: n + 1 }, () => new Uint16Array(m + 1));
      for (let i = n - 1; i >= 0; i--) for (let j = m - 1; j >= 0; j--) L[i][j] = x[i] === y[j] ? L[i + 1][j + 1] + 1 : Math.max(L[i + 1][j], L[i][j + 1]);
      let i = 0, j = 0, o = "";
      while (i < n && j < m) { if (x[i] === y[j]) { o += esc(x[i]); i++; j++; } else if (L[i + 1][j] >= L[i][j + 1]) { if (x[i].trim()) o += `<del>${esc(x[i])}</del>`; else o += x[i]; i++; } else { if (y[j].trim()) o += `<ins>${esc(y[j])}</ins>`; else o += y[j]; j++; } }
      while (i < n) { if (x[i].trim()) o += `<del>${esc(x[i])}</del>`; i++; } while (j < m) { if (y[j].trim()) o += `<ins>${esc(y[j])}</ins>`; j++; }
      return o;
    };
    const wxRaw = k => lastR?.wxtext?.[k] || "", wxMine = k => WX[k] || lastR?.wxtext?.[k + "_rule"] || wxRaw(k);
    const NAME = { now: "종합", d1: "전망", prc: "예상 강수" };
    const drawWxText = () => {
      const b = ov.querySelector(".dwxt"); if (!lastR?.wxtext) return;
      ov.querySelectorAll(".dwv b").forEach(x => x.classList.toggle("on", x.dataset.wv === WX.view));
      const row = k => {
        const raw = wxRaw(k); if (!raw) return "";
        const body = WX.view === "raw" ? esc(raw) : WX.view === "diff" ? diffH(raw, wxMine(k)) : esc(wxMine(k));
        return `<div class="wl"><em>${NAME[k]}</em><div class="tx" data-k="${k}"${WX.view === "ai" ? ' contenteditable="true" spellcheck="false"' : ""}>${body.replace(/\n/g, "<br>")}</div></div>`;
      };
      const ch = K.filter(k => wxRaw(k) && wxRaw(k) !== wxMine(k)).length;
      b.innerHTML = (K.some(wxRaw) ? K.map(row).join("") : `<div class="hint" style="padding:6px 4px">통보문을 받지 못했습니다 — 새로 받기를 눌러 보세요</div>`)
        + (WX.view === "ai" ? `<p class="dwn">${K.some(k => WX[k]) ? "✨ AI가 다듬은 글" : "규칙으로 다듬은 글"}${ch ? "" : " · 바뀐 곳 없음"} · 글을 눌러 바로 고칠 수 있습니다<a href="#" class="dlnk" data-q="wxai">✨ 다시 다듬기</a></p>${wxAskH(WX)}` : WX.view === "raw" ? `<p class="dwn">원문 그대로 넣습니다</p>` : "");
      wxAskBind(b, (s, share) => wxAI(false, s, share), WX, () => {
        drawWxText(); preview();
        P("저장", wxVals()).catch(er => toast("복원한 글 저장 실패 · " + esc(er.message), 5000));
      });
      b.querySelectorAll("[contenteditable]").forEach(d => d.onblur = () => {
        const s = d.innerText.replace(/ /g, " ").trim(); if (s === wxMine(d.dataset.k)) return;
        WX[d.dataset.k] = s; WX.src = Object.fromEntries(K.filter(wxRaw).map(k => [k, wxRaw(k)])); P("저장", wxVals()).catch(() => { }); preview();
      });
    };
    const track = p => review ? review.wait(p) : p;
    const wxAI = (auto, ask, share) => track(doWxAI(auto, ask, share));
    const doWxAI = async (auto, ask, share = false) => {
      if (WX.busy || !lastR?.wxtext) return;
      const texts = {}; K.forEach(k => { const s = wxRaw(k); if (s) texts[k] = s; }); if (!Object.keys(texts).length) return;
      WX.busy = true; WX.ran = true; ov.querySelector(".dwxs").classList.add("busy"); aiSay(ask ? "AI가 말씀대로 고치는 중" : "AI가 기상 글 다듬는 중");
      try {
        const r = await P("기상다듬기", { texts, prompt: WX.prompt, ...(ask ? { ask, share, prev: Object.fromEntries(Object.keys(texts).map(k => [k, wxMine(k)])) } : {}) });
        if (r?.ok === false) throw new Error(r.error || "서버 AI 실패");
        if (!ov.isConnected || Object.entries(texts).some(([k, text]) => wxRaw(k) !== text)) return;
        WX.previous = auto ? null : { src: WX.src, ...Object.fromEntries(Object.keys(texts).map(k => [k, WX[k]])) };
        if (ask) { WX.askDraft = ""; toast(r.saved ? "<b>✓</b> 고쳤습니다 — 이 말은 서버에 쌓여 다음 다듬기부터 모든 PC가 씁니다(⚙에서 보고 지우기)" : share ? "고쳤지만 공통 지시를 저장하지 못했습니다" : "이번 요청에만 적용했습니다", 6000); }
        K.forEach(k => WX[k] = String(r.texts?.[k] || "").trim()); WX.src = texts;
        WX.mode = "ai"; WX.view = "ai";
        P("저장", wxVals()).catch(() => { });
        preview();
      } catch (er) { if (!auto) toast(`<b style="color:var(--bad)">AI 다듬기 못 함</b> ${esc(er?.message || er)} — 규칙으로 다듬은 글을 넣습니다`, 7000); }
      finally { WX.busy = false; ov.querySelector(".dwxs").classList.remove("busy"); aiSay(null); drawWxText(); }
    };
    /* 발표 시각 칸 + '통보문 HH시 발표 나오면 자동으로 만들기'(사용자 2026-12-16) — 통보문은 05 · 11 · 17시 발표.
       보고 시각의 발표가 아직이면 띠로 알리고, 단추를 누르면 2분마다 다시 받다가 나오면 (AI 다듬기 설정대로) 다듬고 바로 만든다 */
    const KURL = { 개황: "https://www.weather.go.kr/w/weather/forecast/short-term.do", 특보: "https://www.weather.go.kr/w/weather/warning/status.do" };
    const ISS = [17, 11, 5].find(h => +HH >= h), want = ISS ? `${ymd}${String(ISS).padStart(2, "0")}00` : "";
    let armed = false, waitK = 0;
    const showBasis = r => {
      const find = re => (r.basis || []).find(x => re.test(x.name || ""));
      ov.querySelector(".dbx").innerHTML = [["개황", /통보문/], ["특보", /특보/]].map(([k, re]) => {
        const x = find(re), h = (x?.at || "").match(/(\d{1,2})시/);
        return `<a href="#" data-url="${KURL[k]}" title="${esc(x ? `${x.name} ${x.at}` : k === "특보" ? "발효 중인 특보 없음" : `${k} 못 받음`)} — 기상청에서 보기"><i>${k}</i><b${h ? "" : ' class="no"'}>${h ? h[1].padStart(2, "0") : "—"}<small>${h ? "시" : ""}</small></b></a>`;
      }).join("");
      const w = ov.querySelector(".kkwait"), tf = String(r.tmfc || ""), late = want && tf.length >= 10 && tf.slice(0, 12).padEnd(12, "0") < want;
      clearTimeout(waitK);
      if (late) {
        const got = `${+tf.slice(4, 6)}/${+tf.slice(6, 8)} ${tf.slice(8, 10)}시`;
        w.innerHTML = armed
          ? `⏳ 통보문 <b>${String(ISS).padStart(2, "0")}시</b> 발표를 기다리는 중 — 나오면 ${WX.mode === "ai" ? "AI로 다듬고 " : ""}<b>저절로 만듭니다</b>(2분마다 확인 · 창은 열어 두세요) <a href="#" class="dlnk" data-q="kkoff">그만두기</a>`
          : `⏳ 통보문 <b>${String(ISS).padStart(2, "0")}시</b> 발표가 아직입니다 — 지금은 ${got} 발표로 그렸습니다 <button class="btn sm pri" data-q="kkon">${String(ISS).padStart(2, "0")}시 발표 나오면 자동으로 만들기</button>`;
        w.hidden = false;
        if (armed) waitK = setTimeout(() => { wantFresh = true; preview(); }, 120000);
      } else {
        w.hidden = true;
        if (armed && tf) { armed = false; autoGo(); }
      }
    };
    const autoGo = async () => {
      toast(`<b>✓</b> 통보문 ${String(ISS).padStart(2, "0")}시 발표가 나왔습니다 — ${WX.mode === "ai" ? "다듬고 " : ""}만듭니다`, 5000);
      for (let i = 0; i < 4 && !WX.busy && WX.mode === "ai" && !K.some(k => WX[k]); i++) await new Promise(r => setTimeout(r, 500));   // 저절로 다듬기가 시작되기를 잠깐
      while (ov.isConnected && (WX.busy || (ov.querySelector('[data-q="ok"]').disabled && !ov.querySelector(".rv-error")))) await new Promise(r => setTimeout(r, 500));
      ov.querySelector('[data-q="ok"]')?.click();
    };
    const showWx = r => {
      lastR = r; showBasis(r);
      const warn = (r.log || []).filter(l => /^(⚠|📢)/.test(l)), st = ov.querySelector(".dwxst");
      st.textContent = warn.length ? `알림 ${warn.length}` : (r.when ? `${r.when} 조회` : ""); st.title = (r.log || []).join("\n"); st.classList.toggle("warn", !!warn.length);
      if (K.some(k => WX[k] && (WX.src[k] || "").trim() !== (r.wxtext?.[k] || "").trim())) { K.forEach(k => WX[k] = ""); WX.src = {}; WX.ran = false; WX.previous = null; }   // 새 발표 — 옛 원문을 다듬은 글은 버린다
      drawWxText();
      if (!WX.ran && !K.some(k => WX[k]) && WX.mode === "ai" && K.some(k => r.wxtext?.[k])) wxAI(true);   // 그날 다듬은 글이 없으면 한 번 저절로
    };
    const draw = r => {
      if (pngU) URL.revokeObjectURL(pngU);
      const bin = Uint8Array.from(atob(r.png || ""), c => c.charCodeAt(0));
      pngU = bin.length ? URL.createObjectURL(new Blob([bin], { type: "image/png" })) : "";
      pv.innerHTML = `<div class="kkb"><span class="dpgb">글</span><pre>${esc(r.text || "")}</pre></div>${pngU ? `<div class="kki"><span class="dpgb">그림</span><img src="${pngU}" alt="카톡보고 그림 미리보기"></div>` : ""}`;
    };
    const preview = () => {
      if (!ov.isConnected) return;
      const rev = review?.start();
      clearTimeout(tmr);
      tmr = setTimeout(async () => {
        if (busy || !wxReady) { again = true; return; }
        const fresh = wantFresh || !gotWx; wantFresh = false; busy = true;
        clearInterval(tick);
        if (fresh) {
          const t0 = Date.now(), say = () => aiSay(`기상청 자료 가져오는 중 · ${Math.round((Date.now() - t0) / 1000)}초`); say(); tick = setInterval(say, 1000);
          if (!pv.querySelector(".kkb")) pv.innerHTML = `<div class="dwload"><i>✨</i><b>기상청 자료 가져오는 중</b><small>특보 · 통보문 · 관측을 받아 카톡 글과 그림을 그립니다</small></div>`;
        } else aiSay("다시 그리는 중");
        let r = null, err = null;
        try { r = await P("실시간", { ...wxOpts(), ...wxVals() }, t, fresh); } catch (e) { err = e; }
        busy = false; clearInterval(tick); aiSay(null);
        if (!err && review.valid(rev)) { gotWx = true; draw(r); showWx(r); }
        await review?.finish(rev, r, err);
        if (again) { again = false; preview(); }
      }, 300);
    };
    ov.addEventListener("click", e => {
      const u = e.target.closest(".dbx [data-url]"); if (u) { e.preventDefault(); Promise.resolve(API.open_url(u.dataset.url)).then(ok => { if (ok == null) window.open(u.dataset.url, "_blank"); }); }
    });
    ov.addEventListener("click", async e => {
      const wv = e.target.closest("[data-wv]"); if (wv) { WX.view = wv.dataset.wv; if (wv.dataset.wv !== "diff") WX.mode = wv.dataset.wv; drawWxText(); P("저장", wxVals()).catch(() => { }); preview(); return; }
      const b = e.target.closest("[data-q]"), q = b?.dataset.q; if (!q) return;
      if (b.tagName === "A") e.preventDefault();
      if (q === "x") return close(false);
      if (q === "wxnew") { wantFresh = true; preview(); return; }
      if (q === "kkon") { armed = true; wantFresh = true; preview(); return; }
      if (q === "kkoff") { armed = false; if (lastR) showBasis(lastR); return; }
      if (q === "wxai") { wxAI(false); return; }
      if (q === "wxp") { const pe = ov.querySelector(".dpe"); pe.hidden = !pe.hidden; pe.querySelector("textarea").value = WX.prompt; if (!pe.hidden) wxLessons(pe, P); return; }
      if (q === "wxpx") { ov.querySelector(".dpe").hidden = true; return; }
      if (q === "wxp0") { ov.querySelector(".dpt2").value = PROMPT0; return; }
      if (q === "wxps") { WX.prompt = ov.querySelector(".dpt2").value.trim() || PROMPT0; ov.querySelector(".dpe").hidden = true; P("저장", { wx_prompt: WX.prompt === PROMPT0 ? "" : WX.prompt }).catch(() => { }); wxAI(false); return; }
      if (q === "ok") {
        const result = await review.save(() => P("저장", { ...wxOpts(), ...wxVals() }));
        if (result) close(result);
        return;
      }
      if (q === "tmp") {
        try { await P("저장", { ...wxOpts(), ...wxVals() }); } catch (er) { toast(`<b style="color:var(--bad)">저장 못 함</b> ${esc(er.message || er)}`, 6000); return; }
        toast("<b>✓</b> 임시저장했습니다 — 다시 열면 이어서 합니다", 3000);
      }
    });
    drawerPanel("kakao", ov.querySelector(".dwxbox")).then(() => {
      wxEl = ov.querySelector(".dwxbox .set-in");
      ["input", "change"].forEach(ev => wxEl?.addEventListener(ev, () => preview()));
    }).finally(() => { wxReady = true; preview(); });
  });
}
window.kakaoDlg = kakaoDlg;

/* 대처상황 보고 — 실시간 창(사용자 2026-12-16). 왼쪽: 기간(시작 · 끝) · 제목(비우면 저절로) · 종류(글 · 넣을 것 기본값) · 특보(지금 경남 특보를 보이고
   표 · 줄 · 넣지 않음, 어느 특보를 넣고 나머지는 '기타'로 · 뺄지) · 넣을 것(현재기온 · 내일 최저 · 적설 · 강수 · 다우 · 결빙) · 기온 출처 · 그림 셋 · 대처 글.
   오른쪽: 고른 대로 채운 보고서. 자료는 기간 시작 · 기온 출처 · 그림이 바뀔 때만 다시 받는다 */
const RSP_KINDS = {
  "강우·결빙": { wrn: ["호우", "대설", "한파"], rows: [1, 1, 1, 1], daw: 1, icing: 1, plan: "제설·결빙 대응 및 취약구간 순찰 등", act: "" },
  "호우": { wrn: ["호우"], rows: [0, 0, 0, 1], daw: 1, icing: 0, plan: "호우 피해 예방을 위한 기상·피해상황 모니터링 및 홍보 철저", act: "하천변 · 지하차도 등 위험지역 예찰 및 통제" },
  "대설": { wrn: ["대설", "한파"], rows: [1, 1, 1, 0], daw: 0, icing: 1, plan: "제설·결빙 대응 및 취약구간 순찰 등", act: "제설제 사전 살포 및 제설 장비 · 인력 대기" },
  "한파": { wrn: ["한파"], rows: [1, 1, 0, 0], daw: 0, icing: 1, plan: "한파 피해 예방을 위한 기상·피해상황 모니터링 및 홍보 철저", act: "취약계층 안부 확인 및 한파쉼터 운영" },
  "강풍·풍랑": { wrn: ["강풍", "풍랑"], rows: [0, 0, 0, 1], daw: 0, icing: 0, plan: "강풍·풍랑 피해 예방을 위한 기상·피해상황 모니터링 및 홍보 철저", act: "선박 대피 · 결박 및 옥외 시설물 점검" },
};
const RSP_PICS = [["alert", "특보 지도"], ["ta", "기온 분포"], ["sd", "신적설 분포"], ["sat", "위성영상"], ["radar", "레이더"], ["qpf", "강수 예측"], ["none", "넣지 않음"]];
async function respondDlg() {
  const P = (fn, ...a) => API.p("opt_respond", fn, a).then(r => { if (!r?.ok) throw new Error(r?.err || "실패"); return r.v; });
  let v = {}; try { v = (await P("읽기"))?.v || {}; } catch { }
  const now = baseT(), ymd = now.slice(0, 8);
  const iso = s => `${s.slice(0, 4)}-${s.slice(4, 6)}-${s.slice(6, 8)}`, dig = s => String(s || "").replace(/\D/g, "").slice(0, 8);
  const yest = (() => { const d = new Date(+ymd.slice(0, 4), +ymd.slice(4, 6) - 1, +ymd.slice(6, 8) - 1); return `${d.getFullYear()}${String(d.getMonth() + 1).padStart(2, "0")}${String(d.getDate()).padStart(2, "0")}`; })();
  const mine = v.day === ymd;   // 오늘 고른 것이면 기간 · 제목 · 고른 특보까지 이어서, 아니면 종류 · 넣을 것만
  const K0 = RSP_KINDS[v.kind] ? v.kind : v.kind ? "" : "강우·결빙", base = RSP_KINDS[K0] || RSP_KINDS["강우·결빙"];
  const O = {
    start: mine && dig(v.start) || yest, end: mine && dig(v.end) || ymd, title: mine ? v.title || "" : "",
    preset: K0, kind: v.kind || "강우·결빙", plan: v.plan ?? base.plan, act: v.act ?? base.act,
    alert_mode: ["table", "line", "none"].includes(v.alert_mode) ? v.alert_mode : "line", alert_etc: v.alert_etc !== false,
    wrn: Array.isArray(v.wrn) ? v.wrn : base.wrn, pick: mine && Array.isArray(v.alert_pick) ? v.alert_pick : null,
    rows: Array.isArray(v.rows) ? v.rows.map(x => !!x) : base.rows.map(x => !!x), daw: v.show_daw ?? !!base.daw, icing: v.show_icing ?? !!base.icing,
    temp_src: v.temp_src || "bangjae", pics: Array.isArray(v.pics) ? v.pics : ["alert", "radar", "sat"],
  };
  let alerts = [], alertOk = true;
  const tmOf = () => O.end && O.end < ymd ? `${O.end}2300` : now;   // 지난 날로 끝내면 그날 23시 자료로
  const picked = () => O.pick ?? alerts.filter(a => !O.wrn?.length || O.wrn.includes(a.wrn)).map(a => a.name);
  const args = () => ({
    start: O.start, end: O.end, title: O.title, kind: O.kind, plan: O.plan, act: O.act, alert_mode: O.alert_mode, alert_etc: O.alert_etc,
    ...(alerts.length ? { alert_pick: picked() } : {}), row_now: O.rows[0], row_min: O.rows[1], row_snow: O.rows[2], row_rain: O.rows[3],
    show_daw: O.daw, show_icing: O.icing, temp_src: O.temp_src, pic1: O.pics[0], pic2: O.pics[1], pic3: O.pics[2],
  });
  const saved = () => ({ day: ymd, start: O.start, end: O.end, title: O.title, kind: O.kind, plan: O.plan, act: O.act, alert_mode: O.alert_mode, alert_etc: O.alert_etc,
    wrn: O.wrn, alert_pick: O.pick, rows: O.rows, show_daw: O.daw, show_icing: O.icing, temp_src: O.temp_src, pics: O.pics });
  return new Promise(done => {
    const ov = document.createElement("div"); ov.className = "crop-ov";
    const seg = (q, cur, list) => `<span class="dseg" data-sg="${q}">${list.map(([k, n]) => `<b data-v="${k}"${k === cur ? ' class="on"' : ""}>${n}</b>`).join("")}</span>`;
    const ck = (q, on, n) => `<label class="rck"><input type="checkbox" data-ck="${q}"${on ? " checked" : ""}> ${n}</label>`;
    ov.innerHTML = `<div class="crop-box ddlg dv3 dwr drsp" role="dialog" aria-label="대처상황 보고">
      <div class="dl"><div class="dls2">
        <div class="dtb"><h2 class="dtt">대처상황 보고<span class="rbase"></span></h2><div class="dbw"><span class="dwxst"></span><button class="dupd" data-q="new" title="기상청 · 스방 자료를 새로 받습니다"><i>↻</i>새로 받기</button></div></div>
        <section><h3 class="dh">📅 기간 · 제목</h3><div class="dcard rgrid">
          <label>시작 <input type="date" class="in2" data-in="start" value="${iso(O.start)}"></label>
          <label>끝 <input type="date" class="in2" data-in="end" value="${iso(O.end)}"></label>
          <label class="rw">제목 <input type="text" class="in2" data-in="title" value="${esc(O.title)}" placeholder="비우면 저절로"></label>
          <p class="hint rw">강수량은 시작 날 00시부터 쌓습니다. 끝이 지난 날이면 그날 23시 자료로 만듭니다.</p></div></section>
        <section><h3 class="dh">🏷 종류</h3><div class="dcard">
          <div class="rchips">${Object.keys(RSP_KINDS).map(k => `<button class="rchip${O.preset === k ? " on" : ""}" data-kind="${esc(k)}">${esc(k)}</button>`).join("")}<button class="rchip${O.preset ? "" : " on"}" data-kind="">직접</button></div>
          <label class="rw">종류 글 <input type="text" class="in2" data-in="kind" value="${esc(O.kind)}" title="제목 · (대응시달) 줄에 들어갑니다"></label>
          <p class="hint">종류를 누르면 넣을 특보 · 표 줄 · 대처 글을 그 보고서에 맞게 바꿉니다. 그다음 아래에서 하나씩 고칠 수 있습니다.</p></div></section>
        <section><h3 class="dh">⚠️ 특보 ${seg("alert_mode", O.alert_mode, [["table", "표"], ["line", "줄"], ["none", "넣지 않음"]])}</h3><div class="dcard ralerts"><div class="hint">특보 받는 중…</div></div></section>
        <section><h3 class="dh">📊 넣을 것</h3><div class="dcard rchks">
          ${ck("r0", O.rows[0], "현재기온")}${ck("r1", O.rows[1], "내일 최저")}${ck("r2", O.rows[2], "적설량")}${ck("r3", O.rows[3], "강수량")}${ck("daw", O.daw, "다우 지역")}${ck("icing", O.icing, "결빙 위험")}
          <div class="rw" style="margin-top:6px">현재기온 출처 ${seg("temp_src", O.temp_src, [["bangjae", "스방"], ["gisang", "기상서버"], ["kma", "기상청 AWS"]])}</div></div></section>
        <section><h3 class="dh">🖼 그림</h3><div class="dcard rgrid">${[0, 1, 2].map(i => `<label>그림 ${i + 1} <select class="in2" data-pic="${i}">${RSP_PICS.map(([k, n]) => `<option value="${k}"${O.pics[i] === k ? " selected" : ""}>${n}</option>`).join("")}</select></label>`).join("")}</div></section>
        <section><h3 class="dh">📝 대처 글</h3><div class="dcard rgrid">
          <label class="rw">(조치사항) <input type="text" class="in2" data-in="act" value="${esc(O.act)}" placeholder="비우면 서식 그대로"></label>
          <label class="rw">향후계획 <input type="text" class="in2" data-in="plan" value="${esc(O.plan)}" placeholder="비우면 서식 그대로"></label></div></section>
      </div></div>
      <div class="dr"><div class="dp"><div class="dpp"></div></div>
        <div class="dfl dfab"><button class="btn" data-q="tmp" title="고른 것을 저장해 두고 창은 그대로">임시저장</button><button class="btn pri" data-q="ok">만들기</button></div>
        <button class="dx" data-q="x" title="닫기(Esc) — 만들지 않고 창을 닫습니다">✕</button>
        <div class="dload" hidden><i>✨</i><span></span></div>
      </div></div>`;
    document.body.append(ov);
    const review = liveReview(ov, () => { wantFresh = true; preview(); });
    const pv = ov.querySelector(".dpp"), svgs = [];
    let busy = false, again = false, tmr = 0, tick = 0, wantFresh = false, got = false;
    const close = ok => { ov.querySelectorAll(".dpg img").forEach(img => URL.revokeObjectURL(img.src)); clearTimeout(tmr); clearInterval(tick); document.removeEventListener("keydown", onKey); ov.remove(); done(ok); };
    const onKey = e => { if (e.key === "Escape") close(false); };
    document.addEventListener("keydown", onKey);
    const say = s => { const d = ov.querySelector(".dload"); if (!s) { d.hidden = true; return; } d.querySelector("span").textContent = s; d.hidden = false; };
    const drawAlerts = () => {
      const b = ov.querySelector(".ralerts"), pk = picked();
      if (!alertOk) { b.innerHTML = `<div class="hint">특보를 받지 못했습니다 — 새로 받기를 눌러 보세요</div>`; return; }
      b.innerHTML = (alerts.length ? `<div class="rals">${alerts.map(a => `<label class="ral${a.pending ? " pend" : ""}"><input type="checkbox" data-al="${esc(a.name)}"${pk.includes(a.name) ? " checked" : ""}>
          <b>${esc(a.name)}</b>${a.pending ? `<em>${esc(a.ef || "")} 예정</em>` : ""}<small>${esc(a.regions)}</small></label>`).join("")}</div>`
        : `<div class="hint">지금 경남에 발효 중이거나 예정된 특보가 없습니다 — 보고서에는 '발효 중인 특보 없음'</div>`)
        + (alerts.length ? `<div class="rw" style="margin-top:6px">${ck("etc", O.alert_etc, "고르지 않은 특보는 '기타'로 붙이기")}<span class="hint"> (끄면 뺍니다)</span></div>` : "")
        + (O.alert_mode === "table" ? `<p class="hint">표: 특보 · 수준 · 발효일시 · 해당지역 — 고른 특보가 없으면 줄로 씁니다.</p>` : "");
    };
    const draw = async (r, rev) => {
      const pages = r.pages || [], els = [...pv.querySelectorAll(".dpg")];
      for (let i = 0; i < pages.length; i++) {
        if (svgs[i] === pages[i] && els[i]) continue;
        const u = URL.createObjectURL(new Blob([pages[i]], { type: "image/svg+xml" })), m = new Image(); m.src = u; m.alt = `${i + 1}쪽 미리보기`;
        await m.decode().catch(() => { });
        if (!review.valid(rev)) { URL.revokeObjectURL(u); return; }
        let el = els[i]; if (!el) { el = document.createElement("div"); el.className = "dpg"; el.innerHTML = `<span class="dpgb">${i + 1}쪽</span>`; pv.append(el); }
        const old = el.querySelector("img"); if (old) { URL.revokeObjectURL(old.src); old.replaceWith(m); } else el.prepend(m);
        if (i === 0) markEditedLine(el, svgs[i], pages[i]);
        svgs[i] = pages[i];
      }
      els.slice(pages.length).forEach(e => { URL.revokeObjectURL(e.querySelector("img")?.src || ""); e.remove(); });
      svgs.length = pages.length;
    };
    const preview = () => {
      if (!ov.isConnected) return;
      const rev = review?.start();
      clearTimeout(tmr);
      tmr = setTimeout(async () => {
        if (busy) { again = true; return; }
        busy = true; const fresh = wantFresh; wantFresh = false;
        clearInterval(tick);
        if (!got || fresh) {
          const t0 = Date.now(), s = () => say(`자료 가져오는 중 · ${Math.round((Date.now() - t0) / 1000)}초`); s(); tick = setInterval(s, 1000);
          if (!pv.querySelector(".dpg")) pv.innerHTML = `<div class="dwload"><i>✨</i><b>자료 가져오는 중</b><small>특보 · 통보문 · 기온 · 강수(스방) · 그림을 받아 보고서를 그립니다</small></div>`;
        } else say("다시 그리는 중");
        let r = null, err = null;
        try { r = await P("실시간", args(), tmOf(), fresh); } catch (e) { err = e; }
        busy = false; clearInterval(tick); say(null);
        if (!err && review.valid(rev)) {
          const first = !got; got = true;
          const before = alerts.map(a => a.name).join("|");
          alerts = r.alerts || []; alertOk = r.alert_ok !== false;
          if (first || before !== alerts.map(a => a.name).join("|")) drawAlerts();
          ov.querySelector('[data-in="title"]').placeholder = r.title ? `비우면 「${r.title}」` : "비우면 저절로";
          const b = r.base || ""; ov.querySelector(".rbase").textContent = b ? `${+b.slice(4, 6)}. ${+b.slice(6, 8)}. ${b.slice(8, 10)}시 기준` : "";
          const warn = (r.log || []).filter(l => /^(⚠|📢)/.test(l)), st = ov.querySelector(".dwxst");
          st.textContent = warn.length ? `알림 ${warn.length}` : r.when ? `${r.when} 조회` : ""; st.title = (r.log || []).join("\n"); st.classList.toggle("warn", !!warn.length);
          pv.querySelector(".dwload")?.remove(); await draw(r, rev);
          if (first && alerts.length && picked().length !== alerts.length) again = true;   // 처음엔 특보를 몰라 모두로 그렸다 — 종류에 맞게 다시
        }
        await review?.finish(rev, r, err);
        if (again) { again = false; preview(); }
      }, 300);
    };
    const setPreset = k => {
      O.preset = k; ov.querySelectorAll("[data-kind]").forEach(b => b.classList.toggle("on", b.dataset.kind === k));
      const p = RSP_KINDS[k]; if (!p) { preview(); return; }
      Object.assign(O, { kind: k, plan: p.plan, act: p.act, wrn: p.wrn, pick: null, rows: p.rows.map(x => !!x), daw: !!p.daw, icing: !!p.icing });
      ov.querySelector('[data-in="kind"]').value = k; ov.querySelector('[data-in="plan"]').value = p.plan; ov.querySelector('[data-in="act"]').value = p.act;
      ["r0", "r1", "r2", "r3"].forEach((q, i) => ov.querySelector(`[data-ck="${q}"]`).checked = O.rows[i]);
      ov.querySelector('[data-ck="daw"]').checked = O.daw; ov.querySelector('[data-ck="icing"]').checked = O.icing;
      drawAlerts(); preview();
    };
    ov.addEventListener("click", async e => {
      const kb = e.target.closest("[data-kind]"); if (kb) { setPreset(kb.dataset.kind); return; }
      const sg = e.target.closest(".dseg[data-sg] b[data-v]"); if (sg) {
        const q = sg.parentElement.dataset.sg; O[q] = sg.dataset.v; sg.parentElement.querySelectorAll("b").forEach(x => x.classList.toggle("on", x === sg));
        if (q === "alert_mode") drawAlerts();
        preview(); return;
      }
      const b = e.target.closest("[data-q]"), q = b?.dataset.q; if (!q) return;
      if (q === "x") return close(false);
      if (q === "new") { wantFresh = true; preview(); return; }
      if (q === "ok") {
        const result = await review.save(() => P("저장", saved()));
        if (result) close(result);
        return;
      }
      if (q === "tmp") {
        try { await P("저장", saved()); } catch (er) { toast(`<b style="color:var(--bad)">저장 못 함</b> ${esc(er.message || er)}`, 6000); return; }
        toast("<b>✓</b> 임시저장했습니다 — 다시 열면 이어서 합니다", 3000);
      }
    });
    ov.addEventListener("change", e => {
      const x = e.target;
      if (x.dataset.al !== undefined) { O.pick = [...ov.querySelectorAll("[data-al]:checked")].map(i => i.dataset.al); preview(); return; }
      if (x.dataset.ck) { const k = x.dataset.ck; if (k[0] === "r" && k.length === 2) O.rows[+k[1]] = x.checked; else if (k === "etc") O.alert_etc = x.checked; else O[k] = x.checked; preview(); return; }
      if (x.dataset.pic !== undefined) { O.pics[+x.dataset.pic] = x.value; preview(); return; }
      if (x.dataset.in === "start" || x.dataset.in === "end") { O[x.dataset.in] = dig(x.value) || (x.dataset.in === "start" ? yest : ymd); preview(); }
    });
    ov.addEventListener("input", e => {
      const k = e.target.dataset.in; if (!k || k === "start" || k === "end") return;
      O[k] = e.target.value; if (k === "kind" && O.preset && O.kind !== O.preset) { O.preset = ""; ov.querySelectorAll("[data-kind]").forEach(b => b.classList.toggle("on", b.dataset.kind === "")); }
      preview();
    });
    preview();
  });
}
window.respondDlg = respondDlg;

/* ▶ 바로 만들기(사용자 2026-12-15) — 창 없이 저장된 옵션 그대로. 일일상황보고는 소방 · 행안부 일일상황이 올라왔나 먼저 보고,
   없으면 「올라오면 만들기(1분마다 게시판) / 기상청 자료로만 바로」를 묻는다. 기상상황보고 · 일일상황보고 말고는 예전 [만들기] 그대로 */
async function quickMake(k) {
  if (!window.__TAURI__ || !["daily", "weather", "kakao"].includes(k)) return make(k);   // 카톡도 창 없이 — 기상 글은 만들 때 규칙 다음 AI(설정대로)
  if (k === "daily") {
    if (S.wd) {                                                   // 이미 기다리는 중 — 다시 누르면 그만둘지
      if (await askBox("일일상황보고 — 기다리는 중", "소방 · 행안부 일일상황이 올라오길 1분마다 보고 있습니다. 기다리기를 그만둘까요?", [["keep", "계속 기다리기"], ["stop", "그만두기", 1]]) === "stop") { S.wd.stop(); toast("일일상황보고 기다리기를 그만뒀습니다"); }
      return;
    }
    const ymd = dailyT().slice(0, 8);
    S.chk = "daily"; cardBusyAll();
    let r = {}; try { r = await srcCheck(ymd); } catch { }
    S.chk = null; cardBusyAll();
    const got = ["fire", "mois"].filter(x => r?.[x]?.ok);
    if (got.length < 2) {
      const 이름 = { fire: "🚒 소방 — 소방활동 일일상황보고", mois: "🏛️ 행안부 — 국민 안전관리 일일상황" };
      const rows = ["fire", "mois"].map(x => `<div class="row p2i" style="cursor:default"><span style="flex:1;min-width:0"><b>${이름[x]}</b><small>${r?.[x]?.ok ? `✅ ${esc(r[x].name || "")}` : `⏳ ${esc(String(r?.[x]?.wait || "아직 올라오지 않았습니다").replace(/^⚠️\s*/, ""))}`}</small></span></div>`).join("");
      const a = await askBox(`일일상황보고 (${+ymd.slice(4, 6)}. ${+ymd.slice(6, 8)}.) — 소방 · 행안부 보고서가 아직 없습니다`,
        `<div style="display:grid;gap:8px;margin-bottom:10px">${rows}</div><p style="margin:4px 0 6px">소방 · 행안부 보고서가 올라올 때까지 기다리겠습니까? 아니면 기상청 데이터로만 바로 만들겠습니까?</p>
         <div class="hint" style="font-size:12px">기다리면 1분마다 게시판을 보고, 둘 다 올라오면 바로 만듭니다(창은 닫혀도 됩니다). 기상청 데이터로만 만들면 ${got.length ? "받은 것만 넣고 " : ""}없는 쪽은 1쪽 서식 견본 · 2쪽 빠짐입니다.</div>`,
        [["x", "취소"], ["now", got.length ? "받은 것으로 바로 만들기" : "기상청 데이터로만 바로 만들기"], ["wait", "올라오면 만들기", 1]], true);
      if (a === "wait") return waitDaily(ymd, got.length);
      if (a !== "now") return;
    }
  }
  S.go[k] = Date.now(); cardBusyAll();                            // 작업 알림이 오기 전에도 반짝이게
  setTimeout(() => { delete S.go[k]; cardBusyAll(); }, 8000);
  await API.run(k, "", runT(k), {});
}
S.go = {}; S.wd = null; S.chk = null;
const srcCheck = ymd => API.p("opt_daily", "원자료", [ymd, true]).then(r => { if (!r?.ok) throw new Error(r?.err || "실패"); return r.v; });
/* 소방 · 행안부 일일상황 기다리기 — 1분마다 게시판, 둘 다 올라오면 그 옵션대로 만든다. 카드에 '기다리는 중' */
function waitDaily(ymd, got0) {
  const W = S.wd = { ymd, got: got0, t: 0, busy: false, stop() { clearInterval(W.t); if (S.wd === W) S.wd = null; cardBusyAll(); } };
  W.t = setInterval(async () => {
    if (W.busy) return; W.busy = true;
    let r = {}; try { r = await srcCheck(ymd); } catch { }
    W.busy = false; if (S.wd !== W) return;
    W.got = ["fire", "mois"].filter(x => r?.[x]?.ok).length; cardBusyAll();
    if (W.got === 2) {
      W.stop(); toast("<b>소방 · 행안부 일일상황이 올라왔습니다</b> 일일상황보고를 만듭니다", 6000);
      S.go.daily = Date.now(); cardBusyAll(); setTimeout(() => { delete S.go.daily; cardBusyAll(); }, 8000);
      API.run("daily", "", runT("daily"), {});
    }
  }, 60_000);
  cardBusyAll();
  toast("<b>일일상황보고 — 기다리는 중</b> 1분마다 게시판을 보고, 올라오면 바로 만듭니다(▶ 다시 누르면 그만두기)", 6000);
}
/* 일일상황보고를 만든 뒤 — 사고를 원문과 맞춰 보라고 묻고, [원문 열기]면 소방 · 행안부 파일을 한글로(사용자 2026-12-16).
   AI · 규칙이 같은 원문을 한 건 · 두 건으로 달리 나눌 수 있다(행안부 ※ 줄에 붙은 ② 화재 같은 것) */
/* 낱말 단위 차이 — 빠진 것 <del>, 생긴 것 <ins> */
function wdiff(a, b) {
  const x = a.split(/(\s+)/), y = b.split(/(\s+)/), n = x.length, m = y.length;
  if (n * m > 400000) return `<del>${esc(a)}</del><br><ins>${esc(b)}</ins>`;
  const L = Array.from({ length: n + 1 }, () => new Uint16Array(m + 1));
  for (let i = n - 1; i >= 0; i--) for (let j = m - 1; j >= 0; j--) L[i][j] = x[i] === y[j] ? L[i + 1][j + 1] + 1 : Math.max(L[i + 1][j], L[i][j + 1]);
  let i = 0, j = 0, o = "";
  while (i < n && j < m) { if (x[i] === y[j]) { o += esc(x[i]); i++; j++; } else if (L[i + 1][j] >= L[i][j + 1]) { o += x[i].trim() ? `<del>${esc(x[i])}</del>` : x[i]; i++; } else { o += y[j].trim() ? `<ins>${esc(y[j])}</ins>` : y[j]; j++; } }
  while (i < n) { if (x[i].trim()) o += `<del>${esc(x[i])}</del>`; i++; } while (j < m) { if (y[j].trim()) o += `<ins>${esc(y[j])}</ins>`; j++; }
  return o.replace(/\n/g, "<br>");
}
/* 만든 뒤 확인 — 원문에서 바뀐 글만 표로(자리 · 원문 · 바뀐 글), 원문 열기(사용자 2026-12-16) */
function changeTable(changes) {
  return changes.length
    ? `<div class="chg"><table><thead><tr><th>자리</th><th>원문</th><th>바뀐 글</th></tr></thead><tbody>${changes.map(c => `<tr><td class="at">${esc(c.at)}</td><td>${esc(c.from).replace(/\n/g, "<br>")}</td><td>${wdiff(c.from || "", c.to || "")}</td></tr>`).join("")}</tbody></table></div>`
    : `<p style="margin:4px 0 8px">바뀐 글 없음 — 원문 그대로 넣었습니다.</p>`;
}
async function srcAsk(src, changes = [], key = "daily") {
  const seen = new Set(), L = src.filter(x => x.path && !seen.has(x.path) && seen.add(x.path));
  if (!L.length && !changes.length) return;
  const nm = p => p.split(/[\\/]/).pop();
  const tbl = changeTable(changes);
  const nmK = { daily: "일일상황보고", weather: "기상상황보고" }[key] || "보고서";
  const a = await askBox(`${nmK} — 원문에서 바뀐 글 ${changes.length}곳`,
    tbl + (L.length ? `<p style="margin:10px 0 0;font-size:12.5px;color:var(--ink2)">원문: ${L.map(x => `<b>${esc(x.name)}</b> ${esc(nm(x.path))}`).join(" · ")}</p>` : ""),
    L.length ? [["no", "확인"], ["open", "원문 열기", 1]] : [["no", "확인", 1]], true);
  if (a !== "open") return;
  for (const x of L) if ((await API.open_file(x.path)) === false) toast(`<b style="color:var(--bad)">원문을 못 열었습니다</b> ${esc(x.path)}`, 5000);
}
/* 물음 창 — btns [[값, 글, 주(1)]]. 고른 값(Esc · 바깥 = false) */
function askBox(title, html, btns, raw) {
  return new Promise(done => {
    const ov = document.createElement("div"); ov.className = "crop-ov";
    ov.innerHTML = `<div class="crop-box dwait" role="dialog" aria-label="${esc(title)}" style="width:min(${/class="chg"/.test(html) ? 980 : 600}px,94vw)"><div class="crop-h"><b>${esc(title)}</b></div>
      <div>${raw ? html : `<p style="margin:4px 0 10px">${esc(html)}</p>`}</div>
      <div class="row" style="margin-top:12px"><span style="flex:1"></span>${btns.map(([v, t, p]) => `<button class="btn${p ? " pri" : ""}" data-a="${v}">${esc(t)}</button>`).join("")}</div></div>`;
    const close = v => { document.removeEventListener("keydown", esck, true); ov.remove(); done(v); };
    const esck = e => { if (e.key === "Escape") { e.stopPropagation(); close(false); } };
    document.addEventListener("keydown", esck, true);
    ov.addEventListener("click", e => { const b = e.target.closest("[data-a]"); if (b) close(b.dataset.a); else if (e.target === ov) close(false); });
    document.body.append(ov); ov.querySelector(".btn.pri")?.focus();
  });
}
/* 카드 반짝임 — 만드는 중(run) · 차례 기다림 · 원자료 기다림. 작업 이름이 카드 이름으로 시작하면 그 카드 */
function cardBusyOf(r) {
  if (S.chk === r.key) return ["chk", "확인 중"];
  const js = Object.values(S.jobs || {}).filter(j => (j.state === "run" || j.state === "wait") && (j.name || "").startsWith(r.name));
  if (js.some(j => j.state === "run")) return ["run", `만드는 중 ${pct(js.find(j => j.state === "run"))}%`];
  if (js.length || S.go?.[r.key]) return ["run", "만드는 중"];
  if (r.key === "daily" && S.wd) return ["wait", `소방 · 행안부 기다리는 중 ${S.wd.got || 0}/2`];
  return null;
}
function cardBusyCls(r) { const b = cardBusyOf(r); return b ? ` making ${b[0]}` : ""; }
function cardBusyAll() {
  for (const c of document.querySelectorAll(".card[data-k]")) {
    const r = S.all?.find(x => x.key === c.dataset.k); if (!r) continue;
    const b = cardBusyOf(r);
    c.classList.toggle("making", !!b); ["run", "wait", "chk"].forEach(x => c.classList.toggle(x, b?.[0] === x));
    let t = c.querySelector(".mkst");
    if (b) { if (!t) { t = document.createElement("span"); t.className = "mkst"; c.append(t); } t.innerHTML = `<i></i>${esc(b[1])}`; } else t?.remove();
  }
}

/* 실행 · 진행 */
async function make(k, task, opts) {
  const r = S.all.find(x => x.key === k);
  // 일일상황보고 — 손으로 바꿀 게 많아 [만들기]마다 고르기 창(앞서 고른 것을 채워서). 사용자 2026-12-13
  const runReviewed = result => {
    if (result) return API.run(k, "", result._tm, { _snapshot: result._snapshot });
  };
  if (k === "daily" && !task && window.__TAURI__ && !opts?._sample) {
    const at = await dailyDlg(true);
    if (!at) return;
    return API.run(k, "", at, opts || {});
  }
  // 기상상황보고 — PC 는 실시간 창(옵션 · 기상 글 다듬기 · 미리보기)을 거쳐 만든다(사용자 2026-12-15)
  if (k === "weather" && !task && window.__TAURI__ && window.PANELS?.opt_weather && !opts?._sample) {
    return runReviewed(await weatherDlg());
  }
  // 카톡보고 — PC 는 실시간 창(옵션 · 기상 글 다듬기 · 미리보기)을 거쳐 만든다(사용자 2026-12-15)
  if (k === "kakao" && !task && window.__TAURI__ && window.PANELS?.opt_kakao && !opts?._sample) {
    return runReviewed(await kakaoDlg());
  }
  // 대처상황 보고 — PC 는 실시간 창(기간 · 종류 · 특보 고르기 · 넣을 것 · 미리보기)을 거쳐 만든다(사용자 2026-12-16)
  if (k === "respond" && !task && window.__TAURI__ && !opts?._sample) {
    return runReviewed(await respondDlg());
  }
  if (k === "daily" && !task && !window.__TAURI__ && !opts?._sample) {
    if (!(await dailyDlg(false, true))) {   // 웹 — 그날 안 골랐으면 올라왔나 확인부터
      const w = await dailyWait(); if (!w) return;
      if (w === "pick" && !(await dailyDlg(true))) return;
    } else if (!(await dailyDlg(true))) return;
  }
  if (r?.gui && window.PANELS?.["opt_" + k]) { openDr(k); return; }   // 판이 있는 창 기능은 서랍(실행 단추는 판 안)
  if (r?.gui) { openDr(k); return; }
  await API.run(k, task || "", runT(k, opts), opts || {});
}
/* 상세기상전망보고 — 보통 11시 기준(사용자 2026-12-14). 옵션 기준 시각 → 손으로 바꾼 위 기준 일시 → 그날 11:00 */
function runT(k, opts) {
  if (k !== "winter5") return baseT();
  const at = opts?.at; if (opts) delete opts.at;
  if (at) return at;
  return S.pinned ? baseT() : baseT().slice(0, 8) + "1100";
}
const ui = window.ui = {
  ev(d) {
    if (d.t === "status") { $("status").textContent = d.text || ""; return; }
    if (d.t === "wiki") { window.dispatchEvent(new Event("wiki-changed")); return; }   // 위키 — 새 판 받음 · 고친 글 올림(wiki.js)
    if (d.t === "notice" && d.sticky) { noticeBox(d.title, d.text); return; }
    if (d.t === "notice") { toast(`<b style="color:${d.kind === "error" ? "var(--bad)" : d.kind === "warn" ? "var(--warn)" : "var(--ok)"}">${esc(d.title)}</b> ${esc(d.text).slice(0, 200)}`, 6000); return; }
    const j = S.jobs[d.id] ||= { id: d.id, name: d.name || "작업", state: "wait", step: "", log: [] };
    if (d.name) j.name = d.name;
    if (d.state) { j.state = d.state; if (d.state === "run") { j.t0 = Date.now(); j.est = d.est || 60; } }
    if (d.step) { j.step = d.step; j.stepped = true; }
    if (d.t === "log") { j.log.push(d.text); if (!j.stepped && !j.stopping) j.step = d.text; if (j.log.length > 200) j.log.shift(); }   // 단계 알림이 없는 작업(서버판)은 마지막 로그 줄 — 첫 줄에 박혀 멈춘 것처럼 보였다
    if (d.state === "done") { j.step = `다 됐다 · ${d.took}초`; j.files = d.files || []; toast(`<b>✓</b> ${esc(j.name)} 만들었다`); loadFiles(); dot("jobs"); if (j.files.length) dot("files"); if (d.warn) { dot("basis"); dot("logs"); } }
    if (d.state === "done" && window.__TAURI__ && (d.changes?.length || (d.key === "daily" && d.src?.length))) srcAsk(d.src || [], d.changes || [], d.key);
    if (d.log && (S.tt === "logs" || S.tt === "basis")) loadLogs();
    if (d.state === "stop") { j.step = d.text || "중지했습니다"; toast(`<b style="color:var(--warn)">■</b> ${esc(j.name)} — ${esc(d.text || "중지했습니다")}`, d.text ? 7000 : undefined); }   // text = 만들 수 없는 까닭(태풍이 없다 등)
    if (d.state === "fail") { dot("jobs"); dot("logs"); j.step = d.text; toast(`<b style="color:var(--bad)">✕</b> ${esc(j.name)} — ${esc(d.text).slice(0, 120)}`, 7000); }
    drawJob(j);
  },
};
/* 진행률 — 예상 시간(지난 실측 평균) 대비 지난 시간. 예상을 넘기면 99 를 향해 천천히(끝났다고 거짓말하지 않게) */
function pct(j) {
  if (j.state === "done") return 100;
  if (j.state !== "run" || !j.t0) return 0;
  const r = (Date.now() - j.t0) / 1000 / (j.est || 60);
  return Math.floor(r < .9 ? r * 100 : 99 - 9 * Math.exp(-(r - .9) * 3));
}
function drawJob(j) {
  let e = document.querySelector(`.job[data-id="${j.id}"]`);
  if (!e) { $("jobs").querySelector(".empty")?.remove(); e = document.createElement("div"); e.dataset.id = j.id; e.title = "누르면 로그"; e.onclick = ev => { if (!ev.target.closest("button")) e.classList.toggle("open"); }; $("jobs").prepend(e); }
  e.className = `job ${j.state}${e.classList.contains("open") ? " open" : ""}`;
  const sec = j.t0 ? Math.round(((j.state === "done" || j.state === "fail" ? j.t1 ||= Date.now() : Date.now()) - j.t0) / 1000) : 0;
  const 도는 = j.state === "run" || j.state === "wait";
  e.innerHTML = `<div class="r1">${esc(j.name)}<span>${j.state === "wait" ? "대기" : `${j.state === "run" ? `<b>${pct(j)}%</b> · ` : ""}${sec / 60 | 0}:${pad(sec % 60)}`}</span>${도는 ? `<button class="ic stop" data-stop="${j.id}" title="${j.state === "wait" ? "빼기 — 차례가 와도 만들지 않습니다" : "중지 — 다음 확인 지점에서 끊습니다"}" aria-label="${esc(j.name)} 중지"${j.stopping ? " disabled" : ""}><svg viewBox="0 0 24 24"><rect x="7" y="7" width="10" height="10" rx="1.5"/></svg></button>` : ""}</div><div class="bar"><i style="--p:${pct(j)}%"></i></div>
    <div class="st">${esc(j.step || (j.state === "wait" ? "차례를 기다림 — 같이 만드는 수가 차면 앞 작업이 끝나는 대로 시작" : "시작"))}</div>
    ${j.files?.length ? `<div class="fl">${j.files.map(f => `<button data-p="${esc(f.path)}">${esc(f.name)}</button>`).join("")}</div>` : ""}
    <div class="log">${esc(j.log.slice(-60).join("\n"))}</div>`;
  if (e.classList.contains("open")) { const l = e.querySelector(".log"); l.scrollTop = l.scrollHeight; }
  const n = Object.values(S.jobs).filter(x => x.state === "run" || x.state === "wait").length;
  $("qn").textContent = n ? `${n}` : "";
  document.querySelector('.tbi[data-tt="jobs"]').classList.toggle("run", n > 0);
  drawChips();
}
/* 작업표시줄 왼쪽 — 만드는 중 · 기다리는 보고서마다 칩(이름 · 진행 막대 · %). 누르면 [진행] 창에 그 작업을 펼친다.
   끝나면 칩은 사라지고 오른쪽 [진행] 아이콘의 빨간 점만 남는다. 칩은 제자리에서 고친다(0.5초마다 — 통째로 다시 그리면 누르는 중에 사라진다) */
function drawChips() {
  const box = $("tbjobs"), 도는 = Object.values(S.jobs).filter(x => x.state === "run" || x.state === "wait").sort((a, b) => a.id - b.id);
  const ids = 도는.map(j => String(j.id));
  box.querySelectorAll(".tbj").forEach(c => { if (!ids.includes(c.dataset.job)) c.remove(); });
  for (const j of 도는) {
    let c = box.querySelector(`.tbj[data-job="${j.id}"]`);
    if (!c) { c = document.createElement("button"); c.dataset.job = j.id; c.setAttribute("role", "listitem"); c.innerHTML = `<span class="nm"></span><span class="mini"><i></i></span><b></b>`; box.append(c); }
    const p = pct(j), 말 = j.state === "wait" ? "대기" : `${p}%`;
    c.className = `tbj ${j.state}`;
    c.querySelector(".nm").textContent = j.name;
    c.querySelector(".mini i").style.setProperty("--p", `${j.state === "wait" ? 0 : p}%`);
    c.querySelector("b").textContent = 말;
    c.title = `${j.name} — ${j.step || (j.state === "wait" ? "앞 작업이 끝나면 시작" : "시작")} (누르면 자세히)`;
    c.setAttribute("aria-label", `${j.name} ${말}, 누르면 자세히`);
  }
  $("status").hidden = 도는.length > 0;                  // 칩이 있으면 상태 글은 감춘다(자리가 좁다)
  cardBusyAll();
}
function openJob(id) {
  if (S.tt !== "jobs") trayTab("jobs");
  const e = document.querySelector(`.job[data-id="${id}"]`); if (!e) return;
  e.classList.add("open"); e.scrollIntoView({ block: "nearest" });
  const l = e.querySelector(".log"); if (l) l.scrollTop = l.scrollHeight;
}
/* 작업표시줄 — 진행 · 파일 · 로그 · 자료 기준은 아이콘만. 누르면 위로 작은 창, 볼 것이 생기면 빨간 점(카톡 알림처럼) */
const 창이름 = { jobs: "진행", files: "최근 파일", logs: "로그", basis: "자료 기준" };
S.tt = null;
function dot(t, on = true) {
  if (on && S.tt === t) return;                          // 열어 보고 있으면 점은 안 찍는다
  document.querySelector(`.tbi[data-tt="${t}"]`)?.classList.toggle("new", on);
}
function trayTab(t) {
  if (!t || S.tt === t) {
    const was = S.tt; S.tt = null; $("pop").hidden = true;
    document.querySelectorAll(".tbi").forEach(b => { b.classList.remove("on"); b.setAttribute("aria-expanded", "false"); });
    if (was && $("pop").contains(document.activeElement)) document.querySelector(`.tbi[data-tt="${was}"]`)?.focus();   // 닫으면 연 단추로 돌아간다
    return;
  }
  S.tt = t; dot(t, false);
  $("pop").hidden = false; $("popt").textContent = 창이름[t];
  document.querySelectorAll(".tbi").forEach(b => { b.classList.toggle("on", b.dataset.tt === t); b.setAttribute("aria-expanded", b.dataset.tt === t); });
  document.querySelectorAll("#pop .tp").forEach(p => p.hidden = p.dataset.tp !== t);
  $("trayx").hidden = t !== "jobs";
  if (t === "logs" || t === "basis") loadLogs();
  if (t === "files") loadFiles();
  $("pop").focus({ preventScroll: true });
}
document.querySelector(".taskbar").onclick = e => {
  const c = e.target.closest(".tbj"); if (c) { openJob(c.dataset.job); return; }
  const b = e.target.closest(".tbi"); if (b) trayTab(b.dataset.tt);
};
$("popx").onclick = () => trayTab(null);
document.addEventListener("mousedown", e => { if (S.tt && !e.target.closest("#pop,.tbi,.tbj")) trayTab(null); });
document.addEventListener("keydown", e => { if (e.key === "Escape" && S.tt) trayTab(null); });
$("trayx").onclick = () => {
  document.querySelectorAll(".job.done,.job.fail,.job.stop").forEach(e => { delete S.jobs[e.dataset.id]; e.remove(); });
  if (!$("jobs").children.length) $("jobs").innerHTML = `<div class="empty">만드는 보고서가 없습니다.</div>`;
};
$("wmin").onclick = () => API.minimize?.();
/* 최대화 ↔ 원래 크기 — 단추 · 제목줄 두 번 누르기. 위키는 들어갈 때 넓힌다(wiki.js) */
S.max = false;
async function setMax(on) { const r = await API.maximize?.(on); S.max = typeof r === "boolean" ? r : !!on; $("wmax").title = S.max ? "원래 크기로" : "최대화 (제목줄 두 번 눌러도)"; $("wmax").setAttribute("aria-label", S.max ? "원래 크기로" : "최대화"); return S.max; }
$("wmax").onclick = () => { S.autoMax = false; setMax(!S.max); };
document.querySelector(".tb").addEventListener("dblclick", e => { if (!e.target.closest("button,input,label")) { S.autoMax = false; setMax(!S.max); } });
$("wx").onclick = () => API.close?.();
setInterval(() => Object.values(S.jobs).filter(j => j.state === "run").forEach(drawJob), 500);
/* 꼭 봐야 할 알림(작업 로그의 📢 — 특보 없음 · 현재기온 대신 채움 …) — [확인]을 누를 때까지 남는다. 여럿이면 한 창에 쌓는다 */
function noticeBox(title, text) {
  let ov = document.querySelector(".notice-ov");
  if (!ov) {
    ov = document.createElement("div"); ov.className = "crop-ov notice-ov";
    // 줄이 많아도 [확인]이 화면 밖으로 밀리지 않게 — 목록만 스크롤, 위 ✕ · Esc · 바깥 눌러도 닫힘
    ov.innerHTML = `<div class="crop-box notice-box" role="alertdialog" aria-label="알림" style="max-width:560px"><div class="row" style="align-items:center"><b style="flex:1">알림</b><button class="ic" data-n="ok" aria-label="닫기" title="닫기 (Esc)">✕</button></div><ul class="notice-l"></ul><div class="row"><span style="flex:1"></span><button class="btn pri" data-n="ok">확인</button></div></div>`;
    ov.addEventListener("click", e => { if (e.target === ov || e.target.closest('[data-n="ok"]')) ov.remove(); });
    ov.addEventListener("keydown", e => { if (e.key === "Escape") ov.remove(); });
    document.body.append(ov);
  }
  const li = document.createElement("li"); li.innerHTML = `<b>${esc(title || "")}</b> ${esc(text)}`;
  ov.querySelector(".notice-l").append(li); ov.querySelector('.btn[data-n="ok"]').focus();
}
/* 공지사항 — static/notices.json(새 판마다 같이 실린다). 게시판 창: 목록(최신 위) · 누르면 펼침.
   켤 때 안 읽은 공지가 있으면 그 창을 띄운다(본 것은 이 PC 에 기억 — localStorage notice-seen) */
const NOTICE_KEY = "notice-seen";
const noticeSeen = () => { try { return JSON.parse(localStorage.getItem(NOTICE_KEY) || "[]"); } catch { return []; } };
const noticeMd = lines => lines.map(l => l.startsWith("## ") ? `<h4>${esc(l.slice(3))}</h4>` : l.startsWith("- ") ? `<li>${esc(l.slice(2)).replace(/\*\*(.+?)\*\*/g, "<b>$1</b>")}</li>` : `<p>${esc(l)}</p>`).join("").replace(/(<li>.*?<\/li>)+/g, m => `<ul>${m}</ul>`);
async function noticeLoad() { try { const r = await fetch("notices.json", { cache: "no-store" }); return r.ok ? await r.json() : []; } catch { return []; } }
async function noticeOpen(onlyNew) {
  const all = await noticeLoad(), seen = noticeSeen();
  if (onlyNew && !all.some(n => !seen.includes(n.id))) return;
  document.querySelector(".notice-board")?.remove();
  const ov = document.createElement("div"); ov.className = "crop-ov notice-board";
  ov.innerHTML = `<div class="crop-box nb" role="dialog" aria-label="공지사항"><div class="nb-h"><b>공지사항</b><span style="flex:1"></span><button class="btn" data-nb="x">닫기</button></div>
    <div class="nb-l">${all.map((n, i) => `<details ${(onlyNew ? !seen.includes(n.id) : i === 0) ? "open" : ""}><summary>${seen.includes(n.id) ? "" : '<i class="new">새 글</i>'}<span>${esc(n.title)}</span><small>${esc(n.date)}</small></summary><div class="nb-b">${noticeMd(n.body || [])}</div></details>`).join("") || `<div class="hint">공지가 없습니다.</div>`}</div></div>`;
  const done = () => { try { localStorage.setItem(NOTICE_KEY, JSON.stringify([...new Set([...seen, ...all.map(n => n.id)])])); } catch {} $("notice-dot").hidden = true; ov.remove(); };
  ov.addEventListener("click", e => { if (e.target.closest('[data-nb="x"]') || e.target === ov) done(); });
  document.body.append(ov); ov.querySelector('[data-nb="x"]').focus();
}
$("notice-open").onclick = () => noticeOpen(false);
noticeLoad().then(all => { $("notice-dot").hidden = !all.some(n => !noticeSeen().includes(n.id)); });
/* 기능개선요청 게시판 — 기상 서버 /api/requests(모두가 같은 목록). 위: 쓰기 · 아래: 글 목록(최신 위) */
async function reqOpen() {
  document.querySelector(".req-board")?.remove();
  const ov = document.createElement("div"); ov.className = "crop-ov notice-board req-board";
  ov.innerHTML = `<div class="crop-box nb" role="dialog" aria-label="기능개선요청"><div class="nb-h"><b>기능개선요청</b><small class="hint">고쳐 주었으면 하는 것 · 있었으면 하는 기능 — 모두가 같이 봅니다</small><span style="flex:1"></span><button class="btn" data-rq="x">닫기</button></div>
    <div class="nb-l"><form class="rq-f" autocomplete="off"><input name="title" maxlength="80" placeholder="제목 — 예) 한파 보고서에 읍면동 기온도" aria-label="제목">
      <textarea name="body" maxlength="2000" rows="4" placeholder="내용 — 어느 보고서 · 어느 칸 · 어떻게 되면 좋은지" aria-label="내용"></textarea>
      <div class="row"><input name="who" maxlength="20" placeholder="이름(안 적으면 PC 이름)" aria-label="이름"><span style="flex:1"></span><button class="btn pri" type="submit">올리기</button></div></form>
      <div id="rq-l"><div class="hint">글을 받는 중…</div></div></div></div>`;
  const draw = items => {
    ov.querySelector("#rq-l").innerHTML = items.length ? items.map(n => `<details><summary><i class="st">${esc(n.state || "접수")}</i><span>${esc(n.title)}</span><small>${esc(n.who || "")} · ${esc(n.at)}</small></summary>
      <div class="nb-b">${esc(n.body || "").replace(/\n/g, "<br>")}${n.reply ? `<p class="rq-re"><b>답</b> ${esc(n.reply)}</p>` : ""}</div></details>`).join("") : `<div class="hint">아직 올라온 요청이 없습니다.</div>`;
  };
  const load = async () => {
    const r = await Promise.resolve(API.req_list()).catch(() => null);
    if (!r || !r.ok) { ov.querySelector("#rq-l").innerHTML = `<div class="hint" style="color:var(--bad)">목록을 못 받았습니다 — ${esc(r?.error || "기상 서버에 닿지 않음")}</div>`; return; }
    draw(r.items || []);
  };
  ov.addEventListener("click", e => { if (e.target.closest('[data-rq="x"]') || e.target === ov) ov.remove(); });
  ov.querySelector(".rq-f").addEventListener("submit", async e => {
    e.preventDefault();
    const f = e.target, b = { title: f.title.value.trim(), body: f.body.value.trim(), who: f.who.value.trim() };
    if (!b.title && !b.body) { f.title.focus(); return; }
    f.querySelector("button").disabled = true;
    const r = await Promise.resolve(API.req_post(b)).catch(() => null);
    f.querySelector("button").disabled = false;
    if (!r || !r.ok) return toast(`<b style="color:var(--bad)">못 올렸습니다</b> ${esc(r?.error || "")}`, 5000);
    try { localStorage.setItem("req-who", b.who); } catch {}
    f.title.value = ""; f.body.value = ""; toast("<b>요청을 올렸습니다</b> 고맙습니다", 3000); load();
  });
  try { ov.querySelector('[name="who"]').value = localStorage.getItem("req-who") || ""; } catch {}
  document.body.append(ov); ov.querySelector('[name="title"]').focus(); load();
}
$("req-open").onclick = reqOpen;
/* 판 — 오른쪽 아래 아이콘 옆. 설치판 2026.11.271500 → v2026.11.27.1500(릴리즈 이름과 같게) */
Promise.resolve().then(() => API.app_version()).then(v => {
  if (!v) return;
  const m = /^(\d{4})\.(\d{1,2})\.(\d{2})(\d{4})$/.exec(v);
  $("appver").textContent = m ? `v${m[1]}.${m[2]}.${m[3]}.${m[4]}` : v;
}).catch(() => {});
function toast(h, ms = 2800) { const t = $("toast"); t.innerHTML = h; t.classList.add("on"); clearTimeout(t._t); t._t = setTimeout(() => t.classList.remove("on"), ms); }

/* 사건 */
document.addEventListener("click", e => {
  const st = e.target.closest("[data-stop]"); if (st) {
    e.stopPropagation();
    const j = S.jobs[st.dataset.stop]; if (!j || j.stopping) return;
    j.stopping = true; j.step = j.state === "wait" ? "빼는 중…" : "중지하는 중 — 지금 단계가 끝나는 대로";
    drawJob(j); API.stop(j.id);
    return;
  }
  const w05 = e.target.closest("[data-w05]"); if (w05) { e.stopPropagation(); make(w05.dataset.w05, "wait05"); toast("<b>05시 대기</b> 05시 관측이 올라오면 바로 만듭니다 — [진행]에서 볼 수 있습니다", 4000); return; }
  const w17 = e.target.closest("[data-w17]"); if (w17) { e.stopPropagation(); make(w17.dataset.w17, "wait17"); toast("<b>17시 대기</b> 17시 발표가 올라오면 바로 만듭니다 — [진행]에서 볼 수 있습니다", 4000); return; }
  const pk = e.target.closest("[data-cpick]"); if (pk) { e.stopPropagation(); pickToggle(pk.dataset.cpick); return; }
  if (e.target.closest("#pick-go")) { makePicked(); return; }
  if (e.target.closest("#pick-x")) { S.pick.clear(); draw(); drawPick(); return; }
  const mk = e.target.closest("[data-mk]"); if (mk) { e.stopPropagation(); quickMake(mk.dataset.mk); return; }
  const op = e.target.closest("[data-op]"); if (op) { openDr(op.dataset.op); return; }
  const p = e.target.closest("[data-p]"); if (p) { API.open_file(p.dataset.p); return; }
  const tk = e.target.closest("[data-task]"); if (tk && S.cur) { make(S.cur.key, tk.dataset.task); closeDr(); return; }
  const tg = e.target.closest(".fld .tg span:not(.off)"); if (tg?.parentElement.classList.contains("one")) { tg.parentElement.querySelectorAll("span").forEach(x => { x.classList.toggle("on", x === tg); x.setAttribute("aria-checked", x === tg); }); return; }
  if (tg) { tg.classList.toggle("on"); tg.setAttribute("aria-checked", tg.classList.contains("on")); return; }
  const tab = e.target.closest("#tabs button"); if (tab) { S.tab = tab.dataset.g; draw(); return; }
  const nav = e.target.closest(".nav[data-v]"); if (nav) { closeDr(); S.view = nav.dataset.v; document.querySelectorAll(".nav[data-v]").forEach(x => x.classList.toggle("on", x === nav)); draw(); return; }
  const sf = e.target.closest("[data-side]"); if (sf) { openSide(sf.dataset.k); return; }   // 대시보드 · 감시모드 — 가운데 화면
  const c = e.target.closest(".card");
  // 여러 개 고르기(✓ · Ctrl+누르기)는 뺐다 — 만드는 중에 다른 ▷ 를 누르면 설정 '동시에 만들기' 수만큼 같이 만든다(사용자 2026-12-14)
  if (c && c.dataset.k === "daily" && window.__TAURI__) { make("daily"); return; }   // 일일상황보고 — 고르기 창 하나로(기상 · 1쪽 · 2쪽 · 실시간)
  if (c && c.dataset.k === "weather" && window.__TAURI__ && window.PANELS?.opt_weather) { make("weather"); return; }
  if (c && c.dataset.k === "kakao" && window.__TAURI__ && window.PANELS?.opt_kakao) { make("kakao"); return; }   // 카톡보고 — 실시간 창(옵션 · AI 기상 글 · 글 · 그림 미리보기)   // 기상상황보고 — 실시간 창(옵션 · AI 기상 글 · 미리보기, 사용자 2026-12-15)
  if (c) openDr(c.dataset.k);
});
document.addEventListener("keydown", e => {
  if (e.key === "Escape") { closeDr(); if (typeof closeSettings === "function") closeSettings(); }
  if ((e.ctrlKey || e.metaKey) && e.key === "Enter" && S.cur && !S.cur.gui) $("dgo").click();
  if (e.key === "Enter" && e.target.matches(".card,.file")) e.target.click();
});
$("dx").onclick = closeDr;
/* 서식 변경 — 이 보고서 서식을 한글로 직접 고친다.
 *  Rust 판: 실린 서식을 앱 폴더 '내 서식'에 베껴 열고, 고친 사본이 있으면 그것으로 만든다(app/src/tpl.rs). 항목에 custom 이 온다
 *  파이썬 판: 판이 둘(로컬 · 서버)이면 고르게 */
function loadTpl(r) {
  API.templates(r.key).then(ts => {
    if (S.cur !== r) return;
    S.tpl = ts || [];
    const b = $("dtpl"), t = S.tpl[0];
    b.hidden = !S.tpl.length;
    b.classList.toggle("on", !!t?.custom);
    b.title = WEB ? (t?.custom ? `올린 서식(${t.name}${t.mtime ? " · " + t.mtime : ""})으로 만듭니다 — 내려받기 · 새로 올리기 · 원래 서식으로`
      : "이 서버가 쓰는 서식 — 내려받아 한글에서 고친 뒤 올리면 다음 만들기부터 그 서식으로(핀번호)")
      : t?.custom ? `직접 고친 서식(내 서식\\${t.name}${t.mtime ? " · " + t.mtime : ""})으로 만듭니다 — 눌러서 다시 고치기 · 원래 서식으로`
      : "이 보고서 서식을 한글로 열어 직접 고칩니다 — 저장하면 다음 만들기부터 그 서식으로";
    if (t?.custom && (t.missing?.length || t.broken))
      toast(`<b style="color:var(--warn)">고친 서식 확인</b> ${t.broken ? esc(t.broken) : "원래 칸이 빠졌습니다 — " + t.missing.map(esc).join(", ") + " (그 자료는 안 들어갑니다)"}`, 9000);
  }).catch(() => {});
}
async function openTpl(path) {
  $("tplm").hidden = true;
  const r = await API.open_template(path).catch(e => ({ ok: false, err: e.message }));
  toast(r?.ok ? `<b>✓</b> 한글로 서식을 엽니다${r.made ? " — 실린 서식을 '내 서식'에 베꼈습니다" : ""}. 고치고 저장하면 다음 만들기부터 그 서식으로 만듭니다. 누름틀(칸)은 지우지 마세요`
    : `<b style="color:var(--bad)">서식을 못 열었습니다</b> ${esc(r?.err || "")}`, 8000);
  if (r?.ok && S.cur) loadTpl(S.cur);
}
const WEB = document.documentElement.classList.contains("web");
/* 웹(관리자) — 서버는 한글을 못 여니 내려받아 PC 한글에서 고친 뒤 올린다(server/src/tpl.rs). 올리기는 600KB 조각으로(중계 본문 한도 1MB) */
let TPL_KEY = null;   // 서랍 밖(일일 창)에서 고를 때 그 보고서 키
async function tplGet(key = S.cur?.key) {
  const r = await API.tpl_get(key).catch(e => ({ err: e.message }));
  if (!r?.b64) pinGone(r?.err);
  if (!r?.b64) return toast(`<b style="color:var(--bad)">서식을 못 받았습니다</b> ${esc(r?.err || "")}`, 6000);
  const bin = atob(r.b64), u = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) u[i] = bin.charCodeAt(i);
  const a = document.createElement("a");
  a.href = URL.createObjectURL(new Blob([u])); a.download = r.name;
  document.body.appendChild(a); a.click(); a.remove(); setTimeout(() => URL.revokeObjectURL(a.href), 5000);
  toast(`<b>✓</b> ${esc(r.name)} 을 받았습니다 — 한글에서 고쳐 저장한 뒤 [서식 변경 › 고친 서식 올리기]. 누름틀(칸)은 지우지 마세요`, 8000);
}
async function tplPut(file, key = S.cur?.key) {
  const b = new Uint8Array(await file.arrayBuffer()), CH = 600 * 1024, n = Math.max(1, Math.ceil(b.length / CH));
  let r;
  for (let i = 0; i < n; i++) {
    let s = ""; const part = b.subarray(i * CH, (i + 1) * CH);
    for (let j = 0; j < part.length; j += 0x8000) s += String.fromCharCode.apply(null, part.subarray(j, j + 0x8000));
    toast(`서식 올리는 중… ${i + 1}/${n}`, 2000);
    r = await API.tpl_put(key, i, n, btoa(s)).catch(e => ({ ok: false, err: e.message }));
    if (!r?.ok) { pinGone(r?.err); break; }
  }
  toast(r?.ok ? `<b>✓</b> 서식을 바꿨습니다 — 다음 만들기부터 이 서식으로(앞 것은 '지난 서식'에)${r.missing?.length ? ` · <b style="color:var(--warn)">빠진 칸</b> ${r.missing.map(esc).join(", ")}` : ""}`
    : `<b style="color:var(--bad)">올리지 못함</b> ${esc(r?.err || "")}`, 9000);
  if (S.cur && S.cur.key === key) loadTpl(S.cur);
}
$("tplf").onchange = e => { const f = e.target.files?.[0], k = TPL_KEY || S.cur?.key; e.target.value = ""; TPL_KEY = null; if (f && k) tplPut(f, k); };
async function tplAct(act, key = S.cur?.key) {
  $("tplm").hidden = true;
  if (act === "get") return tplGet(key);
  if (act === "put") { TPL_KEY = key; return $("tplf").click(); }
  if (act === "dir") { await API.template_dir(); return; }
  if (act === "reset") {
    const r = await API.reset_template(key).catch(e => ({ ok: false, err: e.message }));
    if (!r?.ok) pinGone(r?.err);
    toast(r?.ok ? "<b>✓</b> 원래 서식으로 되돌렸습니다 — 고친 것은 '내 서식\\지난 서식'에 있습니다" : `<b style="color:var(--bad)">되돌리지 못함</b> ${esc(r?.err || "")}`, 7000);
    if (S.cur) loadTpl(S.cur);
  }
}
/* 웹 서식 변경 핀번호 — 처음 한 번 묻고 이 탭에 둔다(sessionStorage). 서버가 틀렸다 하면 지우고 다시 묻는다 */
const TPL_PIN = window.TPL_PIN = {
  get: () => { try { return sessionStorage.getItem("tpl_pin") || ""; } catch { return ""; } },
  set: v => { try { v ? sessionStorage.setItem("tpl_pin", v) : sessionStorage.removeItem("tpl_pin"); } catch {} },
};
function tplPin() {
  if (window.REP_ADMIN?.login || TPL_PIN.get()) return Promise.resolve(true);
  const dlg = $("pinv"), inp = $("pin-in"), msg = $("pin-msg");
  inp.value = ""; msg.textContent = ""; dlg.hidden = false; inp.focus();
  return new Promise(done => {
    const end = ok => { dlg.hidden = true; $("pin-f").onsubmit = $("pin-x").onclick = dlg.onclick = null; done(ok); };
    $("pin-x").onclick = () => end(false);
    dlg.onclick = e => { if (e.target === dlg) end(false); };
    dlg.onkeydown = e => { if (e.key === "Escape") { e.stopPropagation(); end(false); } };
    $("pin-f").onsubmit = async e => {
      e.preventDefault();
      const p = inp.value.trim();
      if (!p) { msg.textContent = "핀번호를 넣어 주세요"; return; }
      const r = await API.tpl_pin(p).catch(e => ({ ok: false, err: e.message }));
      if (!r?.ok) { msg.textContent = r?.err || "핀번호가 틀립니다"; inp.select(); return; }
      TPL_PIN.set(p); end(true);
    };
  });
}
/* 서버가 핀번호를 받지 않으면(바뀌었거나 잠김) 들고 있던 것을 지운다 */
const pinGone = err => { if (/핀번호/.test(err || "")) TPL_PIN.set(""); };
$("dtpl").onclick = async e => {
  e.stopPropagation();
  if (WEB && !(await tplPin())) return;
  const ts = S.tpl || [], t = ts[0];
  if (ts.length === 1 && !t.custom && !WEB) return openTpl(t.path);
  const m = $("tplm");
  m.innerHTML = WEB
    ? `<button role="menuitem" data-tact="get"><b>서식 내려받기 <em>지금 쓰는 것</em></b><small>${t.custom ? "올린 서식" : "실린 서식"} · ${esc(t.name)}${t.mtime ? " · " + esc(t.mtime) : ""}</small></button>`
      + `<button role="menuitem" data-tact="put"><b>고친 서식 올리기</b><small>한글에서 고친 .hwp · .hwpx — 이 서버로 만드는 모든 보고서에</small></button>`
      + (t.custom ? `<button role="menuitem" data-tact="reset"><b>원래 서식으로 되돌리기</b><small>올린 것은 지난 서식 폴더로 옮깁니다</small></button>` : "")
    : t?.custom
    ? `<button role="menuitem" data-tpl="${esc(t.path)}"><b>한글로 열어 고치기 <em>지금 쓰는 것</em></b><small>내 서식\\${esc(t.name)}${t.mtime ? " · " + esc(t.mtime) : ""}</small></button>`
      + `<button role="menuitem" data-tact="reset"><b>원래 서식으로 되돌리기</b><small>고친 것은 지난 서식 폴더로 옮깁니다</small></button>`
      + `<button role="menuitem" data-tact="dir"><b>내 서식 폴더 열기</b><small>${esc(MY_TPL_HINT)}</small></button>`
    : ts.map(t => `<button role="menuitem" data-tpl="${esc(t.path)}"><b>${t.판 === "로컬" ? "로컬 — 이 PC" : "서버 — 언레이드"}${t.now ? ' <em>지금 쓰는 것</em>' : ""}</b><small>${esc(t.name)}</small></button>`).join("")
      + `<div class="hint">이 PC 보고서는 '지금 쓰는 것'을 고칩니다. 서버판은 고친 뒤 커밋 · 배포해야 반영됩니다.</div>`;
  m.hidden = !m.hidden;
  if (!m.hidden) m.querySelector("button")?.focus();
};
const MY_TPL_HINT = "업데이트해도 남습니다";
document.addEventListener("click", e => {
  const t = e.target.closest("[data-tpl]"); if (t) { openTpl(t.dataset.tpl); return; }
  const a = e.target.closest("[data-tact]"); if (a) { tplAct(a.dataset.tact); return; }
  if (!e.target.closest("#tplm")) $("tplm").hidden = true;
});
/* 왼쪽 메뉴 접기 — 아이콘만 남긴다(이 PC 에 기억) */
function setFold(on) {
  $("win").classList.toggle("fold", on);
  $("fold").setAttribute("aria-expanded", String(!on));
  $("fold").title = on ? "메뉴 펴기" : "메뉴 접기";
  $("fold").querySelector(".lb").textContent = on ? "메뉴 펴기" : "메뉴 접기";
  document.querySelectorAll(".side .nav").forEach(b => { if (!b.title) b.title = b.textContent.trim(); });
  try { localStorage.setItem("fold", on ? "1" : ""); } catch {}
}
$("fold").onclick = () => setFold(!$("win").classList.contains("fold"));
/* 굴리는 동안만 스크롤 막대(키보드로 굴려도) — 평소엔 숨고 마우스를 올릴 때 보인다(app.css) */
document.addEventListener("scroll", e => { const t = e.target; if (!t.classList) return; t.classList.add("scrolling"); clearTimeout(t._sc); t._sc = setTimeout(() => t.classList.remove("scrolling"), 800); }, true);
try { if (localStorage.getItem("fold")) setFold(true); } catch {}
/* 태풍 4기관 브리핑 — 진행 중인 태풍이 없으면 [만들기] · 태풍 번호를 끄고 샘플만 */
async function tbCheck(r) {
  $("dgo").disabled = true;
  let d; try { d = await API.typhoon_now(); } catch { d = null; }
  if (S.cur !== r) return;
  const 칸 = $("o-typ"), 말 = $("tb-now");
  if (d?.ok && !d.list.length) {
    말.innerHTML = `<b style="color:var(--warn)">현재 태풍이 없어서 만들 수 없습니다</b> — 아래 [샘플 보기]로 어떤 것인지 확인하세요.`;
    if (칸) { 칸.disabled = true; 칸.placeholder = "진행 중인 태풍 없음"; }
    return;
  }
  $("dgo").disabled = false;
  말.textContent = d?.ok ? `진행 중: ${d.list.map(x => `제${x.typ}호 ${x.name}`).join(", ")}` : "기상청에 묻지 못했습니다 — 만들어 보면 태풍이 있는지 확인합니다";
}
document.addEventListener("click", async e => {
  const b = e.target.closest("#tb-view, #tb-save"); if (!b) return;
  b.disabled = true;
  try { const r = await API.brief_sample(b.id === "tb-save"); toast(b.id === "tb-save" ? `<b>✓</b> output 폴더에 받았습니다 — ${esc(r.name)}` : "<b>✓</b> 샘플을 브라우저로 엽니다"); loadFiles(); }
  catch (er) { toast(`<b style="color:var(--bad)">샘플 실패</b> ${esc(er.message || er)}`, 6000); }
  finally { b.disabled = false; }
});
$("dgo").onclick = async () => {
  const r = S.cur; if (!r || $("dgo").disabled) return;
  try { if (S.save) await S.save(); } catch (e) { toast(`<b style="color:var(--bad)">저장 못 함</b> ${esc(e.message)}`, 6000); return; }
  const o = r.server || r.opts?.length ? readOpts(r) : {};
  for (const x of r.opts || []) if (["choice", "multi"].includes(x.type) && o[x.k] !== undefined) x.default = o[x.k];   // 다음에 열어도 고른 그대로(앱은 card_opts 에 기억)
  make(r.key, "", o); closeDr();
};
/* 대시보드 · 감시모드 — 보고서 자리(가운데)에 그 기능의 판을 넓게. 다른 메뉴(보고서 · 위키 · 설정)를 누르면 나온다 */
S.side = null;
async function openSide(k) {
  const r = S.all.find(x => x.key === k); if (!r || !window.PANELS?.["opt_" + k]) { openDr(k); return; }
  closeDr(); if (typeof closeSettings === "function") closeSettings();
  S.side = k; S.sideSave = null;
  document.body.classList.add("side-on");
  document.querySelectorAll(".nav[data-v]").forEach(x => x.classList.remove("on"));
  document.querySelectorAll("[data-side]").forEach(x => x.classList.toggle("on", x.dataset.k === k));
  $("sv-n").textContent = r.name; $("sv-d").textContent = r.desc;
  $("sv-ic").innerHTML = SIDE_IC[k] || esc(r.icon || "");
  $("sv-save").hidden = true;
  $("sv-b").scrollTop = 0;
  const p = await drawerPanel(k, $("sv-b"));
  if (S.side === k && p?.save) { S.sideSave = p.save; $("sv-save").hidden = false; }
}
function leaveSide() {
  if (!S.side) return;
  S.side = null; document.body.classList.remove("side-on");
  document.querySelectorAll("[data-side]").forEach(x => x.classList.remove("on"));
  $("sv-b").replaceChildren();
}
document.addEventListener("click", e => {
  if (!S.side || e.target.closest("[data-side]")) return;
  const n = e.target.closest(".nav[data-v],#wiki-nav,#set-open,#wback"); if (!n) return;
  leaveSide();
  if (n.matches(".nav[data-v]")) n.classList.add("on");
  else if (n.id === "wback") navBack();
}, true);
/* '‹ 보고서' — 대시보드 · 감시모드 · 설정 · 위키 어디서든 위 왼쪽에서 보고서로(사용자 2026-12-16 '메뉴랑 닫기가 너무 멀다') */
function navBack() {
  if (!document.querySelector(".nav[data-v].on")) (document.querySelector(`.nav[data-v="${CSS.escape(S.view)}"]`) || document.querySelector('.nav[data-v="all"]'))?.classList.add("on");
}
$("wback").addEventListener("click", () => {
  if (document.body.classList.contains("set-on") && typeof closeSettings === "function") { closeSettings(); navBack(); }
});
/* 팝업 왼쪽 위 빨간 닫기(맥처럼) — 새로 뜨는 팝업마다 저절로 붙인다. 그 팝업의 닫기(✕ · 닫기 · 취소)를 대신 누른다 */
(() => {
  const CLOSE = '[data-q="x"],[data-nb="x"],[data-rq="x"],.dx';
  const closeOf = box => box.querySelector(CLOSE)
    || [...box.querySelectorAll("button")].find(x => /^(닫기|취소|✕|×)$/.test(x.textContent.trim()));
  const put = box => {
    if (!box || box.querySelector(":scope > .macx") || !closeOf(box)) return;
    const b = document.createElement("button");
    b.className = "macx"; b.type = "button"; b.title = "닫기 (Esc)"; b.setAttribute("aria-label", "닫기");
    b.onclick = e => { e.stopPropagation(); closeOf(box)?.click(); };
    box.classList.add("mx"); box.prepend(b);
  };
  const scan = n => {
    if (n.nodeType !== 1) return;
    if (n.matches(".crop-box[role=dialog]")) put(n);
    n.querySelectorAll?.(".crop-box[role=dialog]").forEach(put);
  };
  new MutationObserver(ms => ms.forEach(m => m.addedNodes.forEach(scan))).observe(document.body, { childList: true, subtree: true });
  scan(document.body);
})();
$("sv-save").onclick = async () => {
  try { await S.sideSave?.(); toast("<b>✓</b> 저장했습니다"); } catch (e) { toast(`<b style="color:var(--bad)">저장 못 함</b> ${esc(e.message)}`, 6000); }
};
$("dsave").onclick = async () => {
  try { await S.save?.(); toast("<b>✓</b> 저장했습니다"); } catch (e) { toast(`<b style="color:var(--bad)">저장 못 함</b> ${esc(e.message)}`, 6000); }
};
$("folder").onclick = e => { e.preventDefault(); API.open_folder(); };
$("logdir").onclick = e => { e.preventDefault(); API.open_logs(); };
/* 오른쪽 칸 [로그] · [자료 기준] — logs/jobs/*.json(작업마다 하나). 탭을 열 때 · 작업이 끝날 때 다시 읽는다 */
const 상태말 = { done: ["✓", "ok"], fail: ["✕", "bad"], stop: ["■", "warn"], run: ["…", ""] };
const 언제 = t => (t || "").slice(5, 16).replace("-", ".").replace(" ", ". ");
async function loadLogs() {
  const ls = S.logs = await API.job_logs().catch(() => null) || [];
  $("logs").innerHTML = ls.map(l => { const [ic, c] = 상태말[l.state] || ["·", ""];
    return `<div class="lg" data-n="${esc(l.file)}"><div class="r1"><span class="si ${c}">${ic}</span><b>${esc(l.name)}</b><small>${언제(l.start)} · ${l.took ?? "-"}초</small></div>${l.text ? `<div class="lt">${esc(l.text)}</div>` : ""}<pre hidden></pre></div>`; }).join("")
    || `<div class="empty">아직 기록이 없습니다. 보고서를 만들면 여기에 남습니다.</div>`;
  const bs = ls.filter(l => l.state === "done" || l.basis?.length || l.warn?.length).slice(0, 15);
  $("basis").innerHTML = bs.map(l => `<div class="bs"><div class="r1"><b>${esc(l.name)}</b><small>${언제(l.start)}</small></div>
    ${l.warn?.length ? `<div class="bw">⚠️ 기상청에서 못 받음 — ${l.warn.map(w => `${esc(w.label)} ${w.fail}/${w.total}번${w.fail === w.total ? "(못 받음)" : ""}`).join(" · ")}<br><small>칸이 비었거나 지난 값일 수 있습니다</small></div>` : ""}
    ${l.basis?.length ? `<dl>${l.basis.map(b => `<dt>${esc(b.name)}</dt><dd>${esc(b.at)}</dd>`).join("")}</dl>`
      : `<div class="lt">자료 기준을 남기지 않는 보고서입니다(이 PC 한글 기능).</div>`}</div>`).join("")
    || `<div class="empty">아직 만든 보고서가 없습니다.</div>`;
}
$("logs").onclick = async e => {
  const r = e.target.closest(".lg"); if (!r) return;
  const pre = r.querySelector("pre");
  if (!pre.hidden) { pre.hidden = true; r.classList.remove("open"); return; }
  r.classList.add("open"); pre.hidden = false;
  if (!pre.dataset.ok) { pre.textContent = "읽는 중…"; const t = await API.job_log(r.dataset.n).catch(() => null); pre.textContent = t || "(기록이 비었습니다)"; pre.dataset.ok = 1; pre.scrollTop = pre.scrollHeight; }
};
$("now").onclick = () => { S.pinned = false; loadAlerts(); };
$("dt").onchange = () => { S.pinned = true; loadAlerts(); };
window.setTheme = t => { document.documentElement.dataset.theme = t || ""; try { localStorage.setItem("theme", t || ""); } catch {} };   // 설정 › 일반 › 화면
try { const t = localStorage.getItem("theme"); document.documentElement.dataset.theme = t === null ? "light" : t; } catch { document.documentElement.dataset.theme = "light"; }   // 기본은 밝게 — 어둡게를 골랐으면("") 그대로

async function boot() {
  const d = await API.init();
  window.BJ = d.bangjae !== false;
  $("c-net").className = window.BJ ? "" : "w"; $("c-net-t").textContent = window.BJ ? "연결" : "안 닿음";   // 행망 — 스방 서버에 닿나(bangjae_bridge.꺼짐)
  S.all = [...d.features.filter(f => !f.side), ...d.server, ...d.features.filter(f => f.side)];
  for (const r of S.all) if (!r.side && r.group && !GROUPS.includes(r.group)) GROUPS.push(r.group);
  $("ver").textContent = d.version;
  $("dt").value = toLocal(d.now);
  $("sidefx").innerHTML = d.features.filter(f => f.side).map(f => `<button class="nav" data-side="${esc(f.name)}" data-k="${esc(f.key)}" title="${esc(f.desc)}">${SIDE_IC[f.key] || `<span style="width:18px;text-align:center">${f.icon}</span>`}${esc(f.name)}</button>`).join("");
  draw(); tick(); setInterval(tick, 20000);
  loadPanels();
  loadFiles(); loadAlerts(); loadServers(); loadEngine();
  setTimeout(checkUpdate, 4000);          // 켜자마자 몰리지 않게 조금 뒤에
  setTimeout(() => noticeOpen(true), 1200);   // 새 판 변경사항 — 안 읽은 공지가 있으면 띄운다
}

/* 설치판 새 판 — 뒤에서 받아 두고 이름 옆에 [새 판 · 다시 켜기]. 안 눌러도 다음에 켤 때 바뀐다(Velopack) */
async function checkUpdate() {
  const r = await API.app_update().catch(() => null);
  if (!r || r.state !== "ready") return;
  const v = $("ver");
  v.hidden = false; v.classList.add("upd");
  v.textContent = `새 판 ${r.ver} · 다시 켜기`;
  v.title = "새 판을 받아 두었습니다 — 누르면 바로 다시 켜서 바꿉니다(안 눌러도 다음에 켤 때 바뀝니다)";
  v.onclick = () => {
    if (Object.values(S.jobs || {}).some(j => j.state === "run" || j.state === "wait") && !confirm("만드는 중인 보고서가 있습니다. 끊고 다시 켤까요?")) return;
    v.textContent = "다시 켜는 중…"; API.update_apply();
  };
  toast(`<b style="color:var(--ok)">새 판 ${esc(r.ver)}</b> 받아 두었습니다 — 다음에 켤 때 바뀝니다(이름 옆을 누르면 지금)`, 7000);
}
if (window.pywebview?.api) boot(); else window.addEventListener("pywebviewready", boot, { once: true });
setTimeout(() => { if (!S.all.length && !window.pywebview) boot(); }, 300);      // 브라우저 미리보기
