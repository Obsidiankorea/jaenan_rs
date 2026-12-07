"use strict";
/* 긴급보고서 옵션 판 — 옛 설정창(emergency/dialog.py)의 세 탭 [긴급보고서] · [강수현황 종합] · [움짤] + 실행 단추.
   파이썬 webui/panels/opt_emergency.py(같은 emergency_prefs.json · 같은 검증). 값은 v 하나에 모으고 칸은 data-k 로 묶는다. */
(() => {
const ST = `<style>
.em-tabs{display:flex;gap:2px;padding:3px;border:1px solid var(--line);border-radius:9px;background:var(--panel2);position:sticky;top:0;z-index:2}
.em-tabs button{flex:1;border:0;background:none;border-radius:6px;padding:5px 4px;font-size:12.5px;color:var(--ink2);font-weight:600}
.em-tabs button.on{background:var(--raised);color:var(--ink)}
.em-row{display:flex;flex-wrap:wrap;align-items:center;gap:6px 8px;font-size:13px}
.em-row>label{color:var(--ink2)}
.em-row input.in2{width:64px}
.em-row input.in2.w{width:170px}
.em .seg{display:inline-flex;flex-wrap:wrap}
.em .seg span{cursor:pointer;user-select:none}
.em [disabled],.em .off{opacity:.4;pointer-events:none}
.em .ck{display:inline-flex;align-items:center;gap:6px;font-size:13px;cursor:pointer;width:auto;height:auto;background:none;border-radius:0}
.em .ck input{accent-color:var(--acc)}
.em .blue{color:var(--acc2);font-size:12px}
.em-run{display:grid;gap:6px}
.em-run .bar{height:5px;border-radius:3px;background:var(--raised);overflow:hidden}
.em-run .bar i{display:block;height:100%;width:40%;background:var(--acc);animation:emrun 1.2s linear infinite}
@keyframes emrun{from{margin-left:-40%}to{margin-left:100%}}
.em-run pre{margin:0;max-height:160px;overflow:auto;font:11px/1.45 var(--mono);color:var(--ink3);white-space:pre-wrap;background:var(--panel2);border-radius:8px;padding:8px}
.em-run textarea{width:100%;min-height:160px}
.em-cases div{display:grid;grid-template-columns:1fr 1.3fr;gap:8px;font-size:12px;color:var(--ink2);padding:2px 0}
.em-crop{position:fixed;inset:0;z-index:50;background:rgba(5,8,12,.72);display:grid;place-items:center}
.em-crop .box{background:var(--panel);border:1px solid var(--line2);border-radius:14px;padding:14px;display:grid;gap:10px;max-width:96vw;max-height:94vh}
.em-crop .two{display:flex;gap:12px;min-height:0}
.em-crop canvas{background:#eee;border-radius:6px;cursor:crosshair;max-height:72vh}
.em-crop .pv{background:#fff;border-radius:6px}
</style>`;

PANELS.opt_emergency = {
  title: "긴급보고서 설정",
  async render(el, call, start) {   // start = 처음 탭(종합 · 움짤 카드는 그 탭부터)
    const D = await call("읽기");
    const v = structuredClone(D.v);
    v.combo_daw_auto = Number(v.combo_daw_n || 0) === 0;
    if (v.combo_daw_auto) v.combo_daw_n = 15;               // 자동이면 칸에는 15를 남겨 둔다(옛 창과 같다)
    let tab = start || "em", job = null, poll = null;
    const q = sel => el.querySelector(sel);              // 판은 붙기 전에 그려진다 — document 가 아니라 el 에서 찾는다

    const E = s => esc(s);
    const seg = (k, opts) => `<span class="seg" data-seg="${k}">${opts.map(([val, t]) => `<span data-v="${E(val)}" class="${String(v[k]) === String(val) ? "on" : ""}" tabindex="0">${E(t)}</span>`).join("")}</span>`;
    const num = (k, cls = "") => `<input class="in2 ${cls}" data-k="${k}" value="${E(v[k] ?? "")}" aria-label="${k}">`;
    const ck = (k, t) => `<label class="ck"><input type="checkbox" data-k="${k}" ${v[k] ? "checked" : ""}>${E(t)}</label>`;
    const sw = (k, t, d = "") => `<div class="row2"><div class="lab"><b>${E(t)}</b>${d ? `<small>${E(d)}</small>` : ""}</div><button class="sw2" data-sw="${k}" role="switch" aria-checked="${!!v[k]}" aria-label="${E(t)}"></button></div>`;
    const card = (h, body) => `<div class="card2"><h3>${h}</h3>${body}</div>`;
    const hint = t => `<div class="hint">${t}</div>`;

    function kindOf(src) { return String(src || "").startsWith("vsrt") ? "vsrt" : "qpf"; }
    function boxText(kind, box) {
      const nm = kind === "vsrt" ? "분포도" : "QPF";
      if (!box) return `[${nm}] 기본 경남 프레임 사용`;
      const [x0, y0, x1, y1] = box;
      return `[${nm}] 직접지정 (${x0},${y0})~(${x1},${y1})  ${x1 - x0}x${y1 - y0}`;
    }

    /* ── [긴급보고서] 탭 ── */
    const tEm = () => `
      ${card("빠른 프리셋 <small>값을 바꾸고 저장한 뒤 곧바로 보고서까지</small>", `<div class="em-row"><button class="btn" data-run="preset3">3시간 예측 보고서</button><button class="btn" data-run="preset6">6시간 예측 보고서</button></div>${hint("3시간 = 표 10분×3시간 · QPF +10분 + 30분 간격 / 6시간 = 표 20분×6시간 · QPF +10분 + 1시간 간격")}`)}
      ${card("강조할 특보 <small>표로 표시 · 고르지 않은 특보는 아래 요약 줄</small>", `<div class="tg" data-multi="codes">${D.codes.map(([c, n]) => `<span data-v="${c}" class="${v.codes.includes(c) ? "on" : ""}" role="checkbox" aria-checked="${v.codes.includes(c)}" tabindex="0">${E(n)}</span>`).join("")}</div>
        ${ck("image", "특보 모자이크 이미지 (별도 저장 시)")}
        <div class="em-row">${ck("compact", "지역 축약: 제외")}${num("threshold")}<label>개 이하면 '전 시군(제외:…)'</label></div>
        ${ck("alert_one_line", "기타특보: 개수만 한 줄로 요약")}`)}
      ${card("강우 현황 기간", `<div class="em-row">${seg("rain_mode", [["days", "날짜"], ["hours", "최근 N시간"]])}</div>
        <div class="em-row ${v.rain_mode === "days" ? "" : "off"}" data-on="rain_mode=days">${seg("rain_days", [["1", "하루"], ["2", "이틀"], ["3", "3일"]])}${num("rain_days")}<label>일</label></div>
        <div class="em-row ${v.rain_mode === "hours" ? "" : "off"}" data-on="rain_mode=hours"><label>최근</label>${num("rain_hours")}<label>시간</label></div>
        ${hint("[날짜] 하루면 총계 없이 일누계만, 사흘 이상은 이전 날들을 한 칸에 누적. [최근 N시간] 오늘 00시가 아니라 최근 N시간만 — 다우지점 순위도 그 N시간 기준.")}`)}
      ${card("표 그림", `<div class="em-row"><label>해상도</label>${seg("img_dpi", [["150", "보통 150"], ["220", "높음 220"], ["300", "아주 높음 300"]])}${num("img_dpi")}<label>dpi</label></div>
        <div class="em-row"><label>형식</label>${seg("img_fmt", [["png", "PNG"], ["svg", "SVG"], ["pdf", "PDF"]])}</div>
        <div class="em-row"><label>실측 표 그림</label>${seg("rain_img_which", [["both", "둘 다(2장)"], ["sigun", "시군별만"], ["daw", "다우지점만"]])}</div>
        <div class="em-row">${ck("daw_compact", "시군별 표의 다우지점을")}${num("daw_compact_n")}<label>곳으로 줄여 한 칸에</label></div>
        ${hint("예측3 · 예측6 · 실측에 함께 적용. SVG · PDF 는 확대해도 안 뭉개지만 한글 · 카톡에 붙여넣을 수 없습니다.")}`)}
      ${card("실측 다우지점", `<div class="em-row"><label>시군당 최대</label>${num("per_sigun")}<label>개, 최대</label>${num("daw_max")}<label>줄 (비 온 시군만)</label></div>
        ${BJ ? `<div class="em-row"><label>자료</label>${seg("daw_src", [["kma", "기상청 AWS(53)"], ["bangjae", "스방(265)"]])}</div>${(D.warn || {}).daw ? `<div class="msg bad" role="note">⚠ ${E(D.warn.daw)}</div>` : ""}` : ""}`)}
      ${card("향후 강수 예측 (읍면동)", `${sw("forecast", "향후 강수 예측 표")}
        <div class="em-row" data-on="forecast"><label>간격</label>${seg("interval", [["10", "10분"], ["20", "20분"], ["30", "30분"], ["60", "60분"]])}</div>
        <div class="em-row" data-on="forecast"><label>시군당</label>${num("fc_per")}<label>개 읍면동, 최대</label>${num("fc_max")}<label>행</label></div>
        <div class="em-row" data-on="forecast"><label>예측시간</label>${seg("fc_hours", [["1", "1h"], ["2", "2h"], ["3", "3h"], ["6", "6h"]])}${ck("fc_xlsx", "xlsx 내보내기(전체)")}</div>`)}
      ${card("경남 강수 예측 이미지", `${sw("qpf", "경남 강수 예측 이미지")}
        <div class="em-row" data-on="qpf">${ck("qpf_hwp", "HWP 삽입")}${ck("qpf_as_char", "글자처럼 취급")}<span class="hint">(끄면 배경/개체, HWP 끄면 그림 저장)</span></div>
        <div class="em-row" data-on="qpf"><label>소스</label>${seg("pic_source", D.pic_sources.map(([k, n]) => [k, n]))}</div>
        <div data-on="qpf">${hint("분포도는 예측 표와 같은 산출물(1시간 간격) — 표와 그림이 일치합니다.")}</div>
        <div class="em-row" data-on="qpf"><label>간격</label>${num("qpf_interval")}<label>분, 최대</label>${num("qpf_hours")}<label>시간</label>${ck("qpf_plus10", "+10분(초기화면) 포함")}</div>
        <div class="em-row" data-on="qpf"><button class="btn" data-crop="em">지도 보고 범위 지정(미리보기)</button><button class="btn" data-clear="em">범위 초기화</button></div>
        <div class="blue" id="em-box"></div>`)}
      ${card("출력", `${sw("hwp", "HWP 표 삽입", "기본, 긴급상황보고.template")}
        ${sw("save_image", "별도 파일로 저장하기", "그림 파일 생성 · 열기")}
        ${sw("table_as_char", "모든 표를 '글자처럼 취급'으로 삽입", "전역")}
        ${sw("hwp_visible", "작성 중 한글 창 보이기", "끄면 더 빠름, 완료 후 자동 표시")}`)}
      ${card("샘플 재현 <small>지난 호우 자료로 — 설정을 저장하고 곧바로 만든다</small>", `<div class="em-row"><select class="in2" data-k="sample_label" style="flex:1">${D.samples.map(s => `<option ${s === v.sample_label ? "selected" : ""}>${E(s)}</option>`).join("")}</select><button class="btn" data-run="sample">샘플 재현 실행</button></div>`)}`;

    /* ── [강수현황 종합] 탭 ── */
    const tCombo = () => `
      ${hint("지금까지 온 비(최근 1시간은 다른 색) + 앞으로 올 비를 한 막대로 — 카톡용 세로 그림 (빠른 단추 [종합])")}
      ${card("그림", `<div class="em-row">${seg("combo_theme", [["light", "밝게"], ["dark", "어둡게"]])}<label>장수</label>${seg("combo_pages", [["1", "1장 (휴대폰 한 화면)"], ["2", "2장 (두 화면 — 시군 더 많이)"]])}</div>
        <div class="em-row"><button class="btn" data-run="combo_preview">미리보기 (샘플 자료로)</button><span class="hint">[긴급보고서] 탭 샘플 재현에서 고른 시각으로, 지금 이 설정대로(저장 안 함)</span></div>`)}
      ${card("빠른 설정 <small>휴대폰 화면에 꽉 차게 (시군 · 지점 수는 자동)</small>", [1, 2].map(p => `<div class="em-row"><label style="width:28px">${p}장</label>${D.combo.presets.map((x, i) => x[1] === p ? `<button class="btn" data-preset="${i}">${E(x[0].split(" · ")[1])}</button>` : "").join("")}</div>`).join("")
        + hint("시군별 3곳 = 시군마다 다우지점 3곳 + 대표, 비가 많은 시군부터 · 다우지점 순위 = 시군 상관없이 많은 순. 누른 뒤 [저장]."))}
      ${card("무엇을 보일까", `<div class="em-row">${seg("combo_unit", [["sigun", "시군별 — 한 시군 한 줄"]])}<label>값</label>${seg("combo_sigun_value", [["max", "시군 안 최다 지점"], ["rep", "대표 관측소"]])}</div>
        <div class="em-row" data-on="combo_unit=sigun"><label>시군 이름 밑 파란 글씨로 다우지점</label>${num("combo_sub_n")}<label>곳 (0 = 안 보임)</label></div>
        <div class="em-row">${seg("combo_unit", [["sigun_daw", "시군별 다우지점 — 시군마다"]])}<span data-on="combo_unit=sigun_daw">${seg("combo_per_sigun", [1, 2, 3, 4, 5].map(n => [String(n), String(n)]))}</span><label>곳</label><span data-on="combo_unit=sigun_daw">${ck("combo_rep_always", "+ 대표 관측소 늘 넣기")}</span></div>
        <div class="em-row">${seg("combo_unit", [["daw", "다우지점 순위 — 시군 무관 상위"]])}<span data-on="combo_unit=daw&!combo_daw_auto">${num("combo_daw_n")}</span><label>개소</label><span data-on="combo_unit=daw">${ck("combo_daw_auto", "화면에 꽉 차게(자동)")}</span></div>`)}
      <div data-on="combo_unit!=daw">${card("어느 시군을 · 어떤 순서로 <small>시군별일 때</small>", `<div class="em-row">${seg("combo_scope", [["all", "전부(들어가는 만큼)"], ["top", "상위 N개 시군만"], ["wet", "비 온 시군만"]])}</div>
        <div class="em-row"><label>상위</label>${num("combo_top_n")}<label>개 시군 · 비 온 시군 기준</label>${num("combo_wet_mm")}<label>mm 이상</label></div>
        ${hint("그림은 휴대폰 한 화면(1080×2340) 크기라 들어가는 만큼만 — 비가 많은 시군부터 넣고, 빠진 시군은 맨 아래 '그 밖 N개 시군' 한 줄.")}
        <div class="em-row">${seg("combo_order", [["rank", "많은 순"], ["fixed", "도 표준 순서"]])}</div>`)}</div>
      ${card("많은 순 기준 <small>다우지점 순위에도 씁니다</small>", `<div class="em-row">${seg("combo_rank_by", D.combo.rank_by)}</div>${hint("표준 순서 = 창원 · 진주 · 통영 … 거창 · 합천.")}`)}
      ${card("지금까지 — 기간 <small>끝은 언제나 기준시각</small>", `<div class="em-row">${seg("combo_period", [["hours", "최근 N시간"], ["today", "오늘 00시부터"], ["days", "N일"], ["since", "지정 시각부터"]])}</div>
        <div class="em-row"><label>최근</label>${num("combo_hours")}<label>시간 · </label>${num("combo_days")}<label>일 (2 = 어제 00시부터, 3 = 그제 00시부터)</label></div>
        <div class="em-row" data-on="combo_period=since"><label>지정 시각</label>${num("combo_since", "w")}<span class="hint">예: 2026-07-19 15:00 (비 시작 시각 등)</span></div>
        ${hint("최근 1시간은 기간과 상관없이 기준시각 앞 60분(매분자료)이고, 막대 안에서 파란색으로 따로 보입니다.")}`)}
      ${card("앞으로 · 그 밖", `<div class="em-row"><label>앞으로</label>${seg("combo_fc_hours", [["0", "안 봄"], ["1", "1시간"], ["3", "3시간"], ["6", "6시간"]])}<span class="hint">(초단기예측 — 6시간까지)</span></div>
        <div class="em-row"><label>'앞으로 · 비 올 시군' 구획: 상위</label>${num("combo_fc_n")}<label>개 시군 (0 = 구획 안 보임)</label></div>
        ${ck("combo_m15", "최근 15분도 작게 적기")}${hint("다우지점 자료(기상청 AWS / 스방)는 [긴급보고서] 탭 설정을 따릅니다.")}`)}
      ${card("나오는 그림", `<div class="em-cases">${D.combo.cases.map(([a, b]) => `<div><span>· ${E(a)}</span><span>${E(b)}</span></div>`).join("")}</div>`)}`;

    /* ── [움짤] 탭 ── */
    const tGif = () => `
      ${hint("앞으로 몇 시간의 예측 지도를 여러 장 넘기고, 아래 표에서 그 시각의 시간 칸을 강조 — 카톡용 GIF (빠른 단추 [움짤])")}
      ${card("지도", `<div class="em-row"><label>소스</label>${seg("gif_source", D.gif_sources)}</div>
        ${hint("분포도 = 1시간 간격, 아래 표와 같은 자료(초단기예측)라 지도 색과 표 값이 맞습니다. QPF = 10분 자료(다른 모델).")}
        <div class="em-row"><label>간격</label><span data-on="!gif_vsrt">${seg("gif_interval", [["10", "10분"], ["20", "20분"], ["30", "30분"], ["60", "1시간"]])}</span><span class="hint">(QPF만 — 분포도는 언제나 1시간)</span></div>
        <div class="em-row"><label>앞으로</label>${seg("gif_hours", [["1", "1시간"], ["2", "2시간"], ["3", "3시간"], ["6", "6시간"]])}<span class="blue" id="gif-n"></span></div>
        <div class="em-row"><label>지도 범위</label>${seg("gif_crop", [["gn", "경남 전체"], ["em", "긴급보고서 범위"], ["own", "움짤 전용"]])}<span data-on="gif_crop=own"><button class="btn" data-crop="gif">지도 보고 범위 지정</button></span></div>
        <div class="hint" id="gif-box"></div>`)}
      ${card("표", `<div class="em-row">${seg("gif_unit", [["emd", "읍면동"], ["sigun", "시군"]])}<label>누적 많은 순</label>${num("gif_rows")}<label>줄 (3~20)</label></div>
        ${hint("시군 = 시간마다 그 시군 읍면동 가운데 가장 많은 값, 누적은 가장 많은 읍면동의 합.")}`)}
      ${card("그림", `<div class="em-row">${seg("gif_theme", [["light", "밝게"], ["dark", "어둡게"]])}<label>한 장</label>${num("gif_sec")}<label>초 (마지막 장은 두 배)</label></div>
        <div class="em-row"><label>폭</label>${seg("gif_width", [["720", "720 (가볍게)"], ["1080", "1080 (선명하게)"]])}</div>
        <div class="em-row"><select class="in2" data-k="gif_sample" style="flex:1">${D.samples.map(s => `<option ${s === D.gif_sample ? "selected" : ""}>${E(s)}</option>`).join("")}</select><button class="btn" data-run="gif_preview">미리보기</button></div>
        ${hint("고른 샘플 시각 자료로, 지금 이 설정대로 만들어 봅니다(저장은 안 함).")}`)}`;

    /* ── [실행] 탭 — 저장된 설정으로 만들기(옛 창 [보고서 생성] · 런처 줄 옆 빠른 단추) ── */
    const tRun = () => `
      ${card("만들기 <small>지금 칸 값을 저장하고 그 설정으로</small>", `<div class="em-row"><button class="btn pri" data-run="report">보고서 생성</button></div>${hint("HWP 표 · 특보 · 예측 · QPF — 다 되면 아래에 보고서 글(복사해 제출)이 나옵니다.")}`)}
      ${card("빠른 단추 <small>보고서 없이 필요한 자료만 — 저장된 설정을 따른다</small>", `<div class="em-row">
        <button class="btn" data-run="quickfc3" title="향후 3시간 강수 예측 (다우지점 누적 순)">예측3</button>
        <button class="btn" data-run="quickfc6" title="향후 6시간 강수 예측 (다우지점 누적 순)">예측6</button>
        <button class="btn" data-run="quickrain" title="지금까지 내린 강수량 표 (시군별 + 다우지점)">실측</button>
        <button class="btn" data-run="quickcombo" title="지금까지 온 비(최근 1시간 강조) + 앞으로 올 비 + 특보 — 카톡용 세로">종합</button>
        <button class="btn" data-run="quickgif" title="앞으로 6시간 강수 분포도 + 시간별·누적 예측 표 — 카톡용 GIF">움짤</button></div>`)}`;

    function paint() {
      el.innerHTML = ST + `<div class="em set-in">
        <div class="hint" id="em-sum">${E(D.summary)}</div>
        <div class="em-tabs" role="tablist">${[["em", "긴급보고서"], ["combo", "강수현황 종합"], ["gif", "움짤"], ["run", "실행"]].map(([k, t]) => `<button data-tab="${k}" class="${tab === k ? "on" : ""}" role="tab" aria-selected="${tab === k}">${t}</button>`).join("")}</div>
        ${tab === "em" ? tEm() : tab === "combo" ? tCombo() : tab === "gif" ? tGif() : tRun()}
        <div class="card2 em-run" id="em-job" ${job ? "" : "hidden"}></div></div>`;
      sync(); drawJob();
    }

    /* 켜고 끄기 · 흐리기(옛 _combo_sync · _gif_sync) */
    function cond(c) {
      return c.split("&").every(p => {
        const neg = p.startsWith("!"), q = neg ? p.slice(1) : p;
        let ok;
        if (q === "gif_vsrt") ok = kindOf(v.gif_source) === "vsrt";
        else if (q.includes("!=")) { const [k, x] = q.split("!="); ok = String(v[k]) !== x; }
        else if (q.includes("=")) { const [k, x] = q.split("="); ok = String(v[k]) === x; }
        else ok = !!v[q];
        return neg ? !ok : ok;
      });
    }
    async function sync() {
      el.querySelectorAll("[data-on]").forEach(e => e.classList.toggle("off", !cond(e.dataset.on)));
      const b = q("#em-box"); if (b) { const k = kindOf(v.pic_source); b.textContent = boxText(k, v[k + "_box"]); }
      const gb = q("#gif-box");
      if (gb) {
        const k = kindOf(v.gif_source), box = v[`gif_${k}_box`];
        gb.textContent = `[${k === "vsrt" ? "분포도" : "QPF"}] ` + ({ gn: "경남 전체(기본 프레임)", em: "긴급보고서 탭에서 지정한 범위(없으면 경남 전체)", own: box ? `움짤 전용 (${box.join(", ")})` : "움짤 전용 — 아직 지정 안 함(경남 전체)" })[v.gif_crop];
      }
      const gn = q("#gif-n"); if (gn) gn.textContent = await call("장수", v).catch(() => "");
    }

    el.addEventListener("click", async e => {
      const t = e.target;
      const tb = t.closest("[data-tab]"); if (tb) { tab = tb.dataset.tab; paint(); return; }
      const sg = t.closest("[data-seg] [data-v]");
      if (sg) {
        const k = sg.closest("[data-seg]").dataset.seg; v[k] = sg.dataset.v;
        el.querySelectorAll(`[data-seg="${k}"] [data-v]`).forEach(x => x.classList.toggle("on", x.dataset.v === v[k]));
        el.querySelectorAll(`[data-k="${k}"]`).forEach(x => { if (x.tagName === "INPUT" && x.type !== "checkbox") x.value = v[k]; });
        if (k === "combo_period" && v[k] === "since" && !String(v.combo_since || "").trim()) { v.combo_since = await call("기본시각"); const i = el.querySelector('[data-k="combo_since"]'); if (i) i.value = v.combo_since; }
        sync(); return;
      }
      const m = t.closest("[data-multi] [data-v]");
      if (m) { m.classList.toggle("on"); m.setAttribute("aria-checked", m.classList.contains("on")); v.codes = [...el.querySelectorAll('[data-multi="codes"] .on')].map(x => x.dataset.v); return; }
      const s = t.closest("[data-sw]"); if (s) { v[s.dataset.sw] = !v[s.dataset.sw]; s.setAttribute("aria-checked", v[s.dataset.sw]); sync(); return; }
      const pr = t.closest("[data-preset]");
      if (pr) {                                         // 빠른 설정 — 값만 바꾸고 저장은 [저장]으로(옛 창과 같다)
        const [name, pages, vals] = D.combo.presets[+pr.dataset.preset];
        v.combo_pages = String(pages);
        for (const [k, x] of Object.entries(vals)) { if (k === "combo_daw_n") v.combo_daw_auto = Number(x) === 0; else v[k] = typeof x === "boolean" ? x : String(x); }
        paint(); toast(`빠른 설정 '${E(name)}' — [저장]하면 [종합]에 반영, [미리보기]로 확인`); return;
      }
      const cr = t.closest("[data-crop]"); if (cr) { crop(cr.dataset.crop); return; }
      const cl = t.closest("[data-clear]"); if (cl) { v[kindOf(v.pic_source) + "_box"] = null; sync(); return; }
      const r = t.closest("[data-run]"); if (r) { run(r.dataset.run); return; }
      const f = t.closest("[data-file]"); if (f) { call("파일열기", f.dataset.file).catch(x => toast(E(x.message))); return; }
      if (t.closest("#em-copy")) { navigator.clipboard?.writeText(q("#em-text").value).then(() => toast("<b>✓</b> 보고서가 클립보드에 복사되었습니다")); }
    });
    el.addEventListener("keydown", e => { if ((e.key === "Enter" || e.key === " ") && e.target.matches("[data-v],[data-tab]")) { e.preventDefault(); e.target.click(); } });
    el.addEventListener("input", e => {
      const k = e.target.dataset.k; if (!k) return;
      v[k] = e.target.type === "checkbox" ? e.target.checked : e.target.value;
      if (e.target.type !== "checkbox") el.querySelectorAll(`[data-seg="${k}"] [data-v]`).forEach(x => x.classList.toggle("on", x.dataset.v === v[k]));
      sync();
    });

    /* 실행 — 딴 스레드에서, 1초마다 진행을 읽는다 */
    async function run(kind) {
      try { const id = await call("실행", kind, v); job = { id, kind, state: "run", log: [], step: "시작" }; }
      catch (e) { toast(`<b style="color:var(--bad)">못 함</b> ${E(e.message)}`, 6000); return; }
      if (tab !== "run" && ["report", "preset3", "preset6", "sample"].includes(kind)) { tab = "run"; paint(); } else drawJob();
      clearInterval(poll);
      poll = setInterval(async () => {
        if (!el.isConnected) { clearInterval(poll); return; }
        try { job = await call("작업", job.id); } catch { clearInterval(poll); return; }
        drawJob();
        if (job.state !== "run") {
          clearInterval(poll);
          toast(job.state === "done" ? `<b>✓</b> 긴급보고서 — 다 됐습니다` : `<b style="color:var(--bad)">✕</b> ${E(job.err)}`, 6000);
          if (job.state === "done" && ["report", "preset3", "preset6", "sample"].includes(job.kind)) { D.summary = await call("요약"); const s = q("#em-sum"); if (s) s.textContent = D.summary; }
        }
      }, 1000);
    }
    function drawJob() {
      const b = q("#em-job"); if (!b || !job) return;
      b.hidden = false;
      const nm = { report: "보고서 생성", saved: "긴급보고서(저장된 설정)", preset3: "3시간 예측 보고서", preset6: "6시간 예측 보고서", sample: "샘플 재현", combo_preview: "종합 미리보기", gif_preview: "움짤 미리보기", quickfc3: "예측3", quickfc6: "예측6", quickrain: "실측", quickcombo: "종합", quickgif: "움짤" }[job.kind] || job.kind;
      b.innerHTML = `<h3>${E(nm)} <small>${job.state === "run" ? `만드는 중 · ${job.sec || 0}초` : job.state === "done" ? `다 됨 · ${job.took}초` : "실패"}</small></h3>
        ${job.state === "run" ? `<div class="bar"><i></i></div><div class="hint">${E(job.step || "")}</div>` : ""}
        ${job.state === "fail" ? `<div class="msg bad">${E(job.err)}</div>` : ""}
        ${job.files?.length ? `<div class="em-row">${job.files.map(f => `<button class="btn" data-file="${E(f)}">${E(f.split(/[\\/]/).pop())}</button>`).join("")}</div>` : ""}
        ${job.text ? `<textarea class="in2" id="em-text">${E(job.text)}</textarea><div class="em-row"><button class="btn pri" id="em-copy">클립보드 복사</button></div>` : ""}
        ${job.log?.length ? `<pre>${E(job.log.join("\n"))}</pre>` : ""}`;
      const pre = b.querySelector("pre"); if (pre) pre.scrollTop = pre.scrollHeight;
    }

    /* 지도 보고 범위 지정 — 옛 qpf_cropper 와 같은 좌표(그 소스의 ref 좌표). 끌어서 지정 · 전체 보기 · 선택 범위 확대 · 지도 새로 받기 */
    async function crop(which) {
      const src = which === "gif" ? v.gif_source : v.pic_source, kind = kindOf(src);
      const key = which === "gif" ? `gif_${kind}_box` : `${kind}_box`;
      const init = v[key] || D.default_box[kind];
      let box = [...init], M, view, drag = null;
      const ov = document.createElement("div"); ov.className = "em-crop";
      ov.innerHTML = `<div class="box" role="dialog" aria-label="범위 지정"><b>[${kind === "vsrt" ? "초단기예보 분포도" : "QPF"}] 왼쪽 지도에서 원하는 범위를 끌어서 지정하세요. 오른쪽은 실제 들어갈 모습입니다.</b>
        <div class="two"><canvas id="cr-map"></canvas><div style="display:grid;gap:6px;align-content:start"><canvas class="pv" id="cr-pv" width="300" height="420"></canvas><div class="hint" id="cr-info"></div></div></div>
        <div class="em-row"><button class="btn" id="cr-all">전체 보기</button><button class="btn" id="cr-zoom">선택 범위 확대</button><button class="btn" id="cr-new">지도 새로 받기</button><span style="flex:1"></span>
        <button class="btn pri" id="cr-ok">확인 (이 범위 사용)</button><button class="btn" id="cr-reset">현재 설정으로</button><button class="btn" id="cr-x">취소</button></div></div>`;
      document.body.appendChild(ov);
      const cv = ov.querySelector("#cr-map"), cx = cv.getContext("2d"), img = new Image();
      const close = () => { ov.remove(); document.removeEventListener("keydown", key2, true); };
      const key2 = e => { if (e.key === "Escape") { e.stopPropagation(); close(); } };
      document.addEventListener("keydown", key2, true);
      const r = () => M.w / M.refw;                                       // ref → 받은 그림 픽셀(폭 비율 — 옛 _ratio 와 같다)
      async function load(fresh) {
        ov.querySelector("#cr-info").textContent = "지도 읽는 중…";
        try { M = await call("지도", kind, !!fresh); } catch (e) { ov.querySelector("#cr-info").textContent = e.message; return; }
        img.onload = () => setView([0, 0, M.w, M.h]); img.src = M.img;
      }
      function setView(vw) {
        let [x0, y0, x1, y1] = vw.map(Number);
        x0 = Math.max(0, x0); y0 = Math.max(0, y0); x1 = Math.min(M.w, x1); y1 = Math.min(M.h, y1);
        if (x1 - x0 < 10 || y1 - y0 < 10) return;
        view = [x0, y0, x1, y1];
        const H = Math.min(window.innerHeight * 0.7, 640), W = Math.min(window.innerWidth * 0.55, 560);
        const s = Math.min(W / (x1 - x0), H / (y1 - y0));
        cv.width = Math.round((x1 - x0) * s); cv.height = Math.round((y1 - y0) * s); view.s = s;
        draw();
      }
      const toCv = b => { const k = r(), s = view.s; return b.map((q, i) => (q * k - view[i % 2]) * s); };
      const fromCv = (a, b2) => { const k = r(), s = view.s; return [a / s + view[0], b2 / s + view[1]].map(q => q / k); };
      function draw(tmp) {
        cx.drawImage(img, view[0], view[1], view[2] - view[0], view[3] - view[1], 0, 0, cv.width, cv.height);
        const [a, b, c, d] = tmp || toCv(box);
        cx.strokeStyle = "red"; cx.lineWidth = 2; cx.strokeRect(Math.min(a, c), Math.min(b, d), Math.abs(c - a), Math.abs(d - b));
        if (!tmp) preview();
      }
      function preview() {
        const pv = ov.querySelector("#cr-pv"), p = pv.getContext("2d"), k = r();
        const [x0, y0, x1, y1] = box.map(q => q * k);
        p.clearRect(0, 0, pv.width, pv.height);
        if (x1 - x0 < 2 || y1 - y0 < 2) return;
        const s = Math.min(pv.width / (x1 - x0), pv.height / (y1 - y0)), w = (x1 - x0) * s, h = (y1 - y0) * s;
        p.drawImage(img, x0, y0, x1 - x0, y1 - y0, (pv.width - w) / 2, (pv.height - h) / 2, w, h);
        const [a, b, c, d] = box;
        ov.querySelector("#cr-info").textContent = `크롭 박스(ref${M.refw}): (${a}, ${b}) ~ (${c}, ${d})\n크기: ${c - a} x ${d - b} px (가로:세로 = ${((c - a) / Math.max(1, d - b)).toFixed(2)}) · ${M.why}`;
      }
      cv.onmousedown = e => { drag = [e.offsetX, e.offsetY]; };
      cv.onmousemove = e => { if (drag) draw([drag[0], drag[1], e.offsetX, e.offsetY]); };
      cv.onmouseup = e => {
        if (!drag) return;
        const [a, b] = drag; drag = null;
        if (Math.abs(e.offsetX - a) < 5 || Math.abs(e.offsetY - b) < 5) { draw(); return; }   // 너무 작으면 무시(오클릭)
        const p1 = fromCv(a, b), p2 = fromCv(e.offsetX, e.offsetY);
        box = [Math.max(0, Math.floor(Math.min(p1[0], p2[0]))), Math.max(0, Math.floor(Math.min(p1[1], p2[1]))),
               Math.min(M.refw, Math.floor(Math.max(p1[0], p2[0]))), Math.min(M.refh, Math.floor(Math.max(p1[1], p2[1])))];
        draw();
      };
      ov.querySelector("#cr-all").onclick = () => setView([0, 0, M.w, M.h]);
      ov.querySelector("#cr-zoom").onclick = () => { const k = r(), [x0, y0, x1, y1] = box.map(q => q * k), mx = (x1 - x0) * 0.6, my = (y1 - y0) * 0.6; setView([x0 - mx, y0 - my, x1 + mx, y1 + my]); };
      ov.querySelector("#cr-new").onclick = () => load(true);
      ov.querySelector("#cr-reset").onclick = () => { box = [...init]; draw(); };
      ov.querySelector("#cr-x").onclick = close;
      ov.querySelector("#cr-ok").onclick = () => {
        if (box[2] - box[0] < 10 || box[3] - box[1] < 10) { toast("크롭 범위가 너무 작습니다. 다시 지정하세요."); return; }
        v[key] = box.map(Math.round); close(); sync();
      };
      load(false);
    }

    paint();
    return { save: async () => { D.summary = await call("저장", v); const s = q("#em-sum"); if (s) s.textContent = D.summary; } };
  },
};
})();
