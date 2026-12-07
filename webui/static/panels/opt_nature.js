"use strict";
/* 호우 대처상황 보고(풍수해보고) 옵션 서랍 — 옛 ⚙(plugins/natural_disaster.옵션그리기)의 칸 전부 + [조정…] 그림 범위 창(plugins/_natural_crop.열기)을 겹창으로 */
PANELS.opt_nature = {
  title: "호우 대처상황 보고 옵션",
  async render(el, call) {
    const d = await call("읽기"), v = d.v, 기준 = OPT.base();
    const 날 = n => { const t = new Date(기준); t.setDate(t.getDate() - n); return `${OPT.ymdh(t).slice(0, 10)} 00:00`; };
    const 끝글 = OPT.ymdh(기준, true).slice(5);
    let h = OPT.card("기간", "",
      OPT.line(OPT.txt("시작"), OPT.inp("nature_start", v.nature_start, { w: 150, ph: 날(1), label: "기간 시작" }),   // 비우면 어제 00시 — 저장되는 칸이라 날짜를 박아 넣지 않고 흐린 글씨로 보인다
        ...[["오늘 00시", 0], ["어제 00시", 1], ["그제 00시", 2]].map(([t, n]) => `<button type="button" class="btn" data-start="${esc(날(n))}">${t}</button>`))
      + OPT.line(OPT.txt("끝"), OPT.inp("nature_end", v.nature_end, { w: 150, ph: OPT.ymdh(기준, true), label: "기간 끝" }), OPT.txt(`비우면 어제 00시 ~ 기준일시(${끝글})`))
      + OPT.hint("예) 2026-10-18 00:00 — 시작이 00시면 강우 표가 'N일', 아니면 '최근 N시간'으로 나옵니다. 시작은 저장되어 1보·2보·최종을 같은 기간으로 이어 만들 수 있습니다."));
    h += OPT.card("제목", "",
      OPT.line(OPT.inp("nature_kind", v.nature_kind ?? "호우", { w: 80, label: "재난 이름" }), OPT.txt("대처상황보고"),
        OPT.inp("nature_tail", v.nature_tail ?? "", { w: 90, list: "o-tails", label: "제목 꼬리" }))
      + `<datalist id="o-tails">${["", "(1보)", "(2보)", "(3보)", "(4보)", "(최종)"].map(x => `<option value="${x}">`).join("")}</datalist>`
      + OPT.hint("예) 10.18~19일 호우 대처상황보고(최종) — 날짜는 기간에서 붙습니다. 꼬리는 골라도, 직접 써도 됩니다."));
    const 고른 = String(v.nature_wrn || "호우").split(",").map(x => x.trim());
    h += OPT.card("특보 이력에 넣을 특보", "",
      OPT.tags("nature_wrn", 고른, d.특보.map(x => [x, x]))
      + OPT.line(OPT.txt("비상단계 칸"), OPT.inp("nature_stage", v.nature_stage, { w: 240, label: "비상단계 칸" }))
      + OPT.hint("예) 상시대비단계 (10.19. 02:00~) — 괄호 앞에서 줄을 바꿔 넣습니다. 비우면 빈칸."));
    if (BJ) h += OPT.card("강우 현황", "시군 강수량 · 누적 평균",
      OPT.radio("nature_rain_src", v.nature_rain_src || "report", [
        ["report", "강우/강풍 보고서 기준", "스방 [보고서 › 강우/강풍] 화면 그대로 — 못 받으면 기상청으로"],
        ["avg", "평균강수량", "스마트 통합 방재시스템 — 못 받으면 기상청으로"], ["aws", "기상청 AWS 대표지점"]])
      + OPT.hint("강우/강풍 보고서 기준은 일일상황보고의 같은 옵션과 같습니다 — 스방 화면은 날짜 단위라 시작이 00시가 아니어도 그날 00시부터 셉니다."));
    if (BJ) h += OPT.card("순간최대 풍속", "강우 표 아래 시군 18곳 · 풍속순위",
      OPT.radio("nature_wind_src", v.nature_wind_src || "aws", [
        ["bangjae", "스방 [강우/강풍] 화면 그대로", "못 받으면 기상청으로"], ["aws", "기상청 AWS 대표지점", "강우와 같은 지점 · 일 최대순간풍속"]])
      + OPT.hint("스방은 조회 마지막 날 00시 ~ 끝 시각, 기상청은 기간에 든 날짜들의 하루 최대값입니다. 서버(지도 보고서 창 · 텔레그램)는 내부망 밖이라 늘 기상청입니다."));
    h += OPT.card("3시간 단위 예상강우량", "[분포도] 칸",
      OPT.line(OPT.txt("오늘부터"), OPT.sel("nature_dist_days", String(v.nature_dist_days ?? 3), [["1", "1일"], ["2", "2일"], ["3", "3일"]], 90, "분포도 날 수"), OPT.txt("한 날 8칸 · 3시간 간격"))
      + OPT.hint("지난 칸은 회색입니다. 순간최대 풍속 제목 · 표는 특보 이력에 태풍 · 강풍을 넣었을 때만 들어가고, 아니면 지웁니다."));
    h += OPT.card("다우지점 칸", "강우 현황 표 아래 한 줄",
      OPT.radio("nature_daw_mode", v.nature_daw_mode || "point", [
        ["point", "다우지점 셋", BJ ? "스방 [강우/강풍] 화면 '다우지점 순위' 그대로" : "강수 표 상위"], ["sigun", "다우시군 셋", "시군 기간누적이 큰 곳"]])
      + (BJ ? OPT.hint("스방을 못 받으면(내부망 밖 · 서버) 다우지점은 강수 표 상위, 다우시군은 강우 현황 값(기상청)으로 대신합니다.") : ""));
    const 범위줄 = (k, 이름) => `<div class="row2"><div class="lab"><b>${이름}</b><small data-desc="${k}">…</small></div><input type="hidden" data-k="${k}" value="${esc(v[k])}"><button type="button" class="btn" data-crop="${k}" data-name="${이름}">조정…</button></div>`;
    h += OPT.card("그림 범위", "미리 보며 직접 조정", 범위줄("nature_acc_view", "누적 강수량") + 범위줄("nature_radar_view", "기상 레이더(HSR)")
      + OPT.hint("범위 창의 지도에서 마우스로 끌어 네모를 그린 뒤 [적용] → [저장] 하면 보고서 그림에 쓰입니다."));
    if (d.데모.length) h += OPT.card("데모", "[데모] 작업이 쓸 호우 때",
      OPT.sel("nature_demo", String(Math.min(+v.nature_demo || 0, d.데모.length - 1)), d.데모.map((t, i) => [String(i), t]), 380, "데모 호우 때")
      + OPT.hint("기간·비상단계는 그때 것으로, 제목 꼬리는 '(데모)'. 기상전망은 지난 통보문 API 가 없어 처음 데모를 돌린 날의 통보문이 저장되어 쓰입니다."));
    h += OPT.card("그 밖", "",
      OPT.line(OPT.txt("특보 훑기 간격(분)"), OPT.inp("nature_step", v.nature_step ?? 10, { type: "number", w: 60, min: 1, max: 60, label: "특보 훑기 간격" }),
        OPT.txt("서식"), OPT.inp("nature_template", v.nature_template ?? "자연재난과호우", { w: 140, label: "서식 이름" }))
      + OPT.hint("발표·발효 시각은 특보 자료 그대로, 해제 시각은 사라진 구간을 분 단위로 다시 좁혀 찾습니다. 서식 = template/ 안의 파일 이름(.template, 없으면 .hwpx)."));
    el.innerHTML = h;
    OPT.wire(el);
    const 설명 = async k => { el.querySelector(`[data-desc="${k}"]`).textContent = await call("범위설명", k, OPT.val(el, k)).catch(e => e.message); };
    ["nature_acc_view", "nature_radar_view"].forEach(설명);
    el.addEventListener("click", e => {
      const s = e.target.closest("[data-start]"); if (s) { OPT.set(el, "nature_start", s.dataset.start); return; }
      const c = e.target.closest("[data-crop]");
      if (c) 범위창(call, c.dataset.crop, c.dataset.name, OPT.val(el, c.dataset.crop), 값 => { OPT.set(el, c.dataset.crop, 값); 설명(c.dataset.crop); });
    });
    return { save: () => call("저장", OPT.read(el)) };
  },
};

/* 그림 범위 창 — 왼쪽 넓은 바탕 지도(515×500)에 끌어 정사각형 네모, 오른쪽 들어갈 그림 미리보기. [적용]은 서랍 칸만 바꾼다(저장은 서랍 [저장]) */
async function 범위창(call, k, 이름, 처음, 적용) {
  const 기본 = k === "nature_acc_view" ? "127.8,35.9,2" : "2,43,32";
  let 값 = 처음 || 기본, 번호 = 0, 시작 = null;
  const o = document.createElement("div");
  o.className = "ocrop"; o.setAttribute("role", "dialog"); o.setAttribute("aria-label", `그림 범위 — ${이름}`);
  o.innerHTML = `<div class="box"><b>그림 범위 — ${esc(이름)}</b>
    <div class="wrap"><div class="map"><div class="m">바탕 지도 불러오는 중…</div><div class="r"></div><div class="d" hidden></div></div>
      <div class="pv"><b style="font-size:13px">들어갈 그림</b><img alt="미리보기" hidden><div class="msg"></div></div></div>
    <div class="hint">왼쪽 지도에서 마우스로 끌어 네모를 그리면 그 범위로 바뀝니다(빨간 네모 = 지금 범위).
      ${k === "nature_acc_view" ? "미리보기는 최근 24시간 누적입니다(보고서는 정한 기간)." : "레이더는 확대가 2배씩이라 가장 가까운 단계로 맞춥니다."}</div>
    <div class="foot"><button type="button" class="btn" data-c="def">기본값</button><button type="button" class="btn pri" data-c="ok">적용</button><button type="button" class="btn" data-c="x">취소</button></div></div>`;
  document.body.appendChild(o);
  const map = o.querySelector(".map"), r = o.querySelector(".r"), dr = o.querySelector(".d"), img = o.querySelector(".pv img"), msg = o.querySelector(".pv .msg");
  const 닫기 = () => { o.remove(); document.removeEventListener("keydown", esc키, true); };
  const esc키 = e => { if (e.key === "Escape") { e.stopPropagation(); 닫기(); } };
  document.addEventListener("keydown", esc키, true);
  const 네모 = async () => { const [x0, y0, x1, y1] = await call("범위네모", k, 값); Object.assign(r.style, { left: `${Math.min(x0, x1)}px`, top: `${Math.min(y0, y1)}px`, width: `${Math.abs(x1 - x0)}px`, height: `${Math.abs(y1 - y0)}px` }); };
  const 미리 = async () => {
    const my = ++번호, 지금 = 값;
    msg.textContent = `${await call("범위설명", k, 값).catch(() => 값)}\n불러오는 중…`;
    const g = await call("범위그림", k, 지금, false).catch(e => ({ src: "", err: e.message }));
    if (my !== 번호) return;                                  // 그새 새 네모 — 지난 그림은 버린다
    img.hidden = !g.src; if (g.src) img.src = g.src;
    msg.textContent = (await call("범위설명", k, 값).catch(() => 값)) + (g.err ? `\n⚠ ${g.err}` : "");
  };
  call("범위그림", k, "", true).then(g => {
    const m = map.querySelector(".m");
    if (g.src) { const b = document.createElement("img"); b.src = g.src; b.alt = "바탕 지도"; map.prepend(b); m.remove(); }
    else m.textContent = `바탕 지도를 못 받았다\n${g.err || ""}`;
  }).catch(e => { map.querySelector(".m").textContent = e.message; });
  네모(); 미리();
  const xy = e => { const b = map.getBoundingClientRect(); return [e.clientX - b.left, e.clientY - b.top]; };
  map.addEventListener("pointerdown", e => { 시작 = xy(e); map.setPointerCapture(e.pointerId); });
  map.addEventListener("pointermove", e => {
    if (!시작) return;
    const [x, y] = xy(e), 변 = Math.max(Math.abs(x - 시작[0]), Math.abs(y - 시작[1]));     // 지도가 정사각형이라 네모도 정사각형
    const x1 = 시작[0] + (x >= 시작[0] ? 변 : -변), y1 = 시작[1] + (y >= 시작[1] ? 변 : -변);
    dr.hidden = false; Object.assign(dr.style, { left: `${Math.min(시작[0], x1)}px`, top: `${Math.min(시작[1], y1)}px`, width: `${변}px`, height: `${변}px` });
  });
  map.addEventListener("pointerup", async e => {
    const s = 시작; 시작 = null; dr.hidden = true;
    if (!s) return;
    const [x, y] = xy(e);
    if (Math.max(Math.abs(x - s[0]), Math.abs(y - s[1])) < 8) return;              // 클릭만 한 것 — 무시
    const 새 = await call("범위값", k, [s[0], s[1], x, y]);
    if (새 !== 값) { 값 = 새; 네모(); 미리(); }
  });
  o.addEventListener("click", e => {
    const c = e.target.closest("[data-c]")?.dataset.c;
    if (c === "x") 닫기();
    if (c === "ok") { 적용(값); 닫기(); }
    if (c === "def") { 값 = 기본; 네모(); 미리(); }
  });
}
