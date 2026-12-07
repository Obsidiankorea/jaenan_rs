"use strict";
/* 설정 판 틀 — 판 화면(static/panels/<이름>.js)이 PANELS 에 스스로 등록한다. 파이썬은 webui/panels/<이름>.py.
   render(el, call) — el 에 그리고, call(함수, ...인자) 로 파이썬을 부른다(실패하면 throw).
   옵션 서랍 판(opt_<기능키>)은 {save: async () => …} 를 돌려준다 — 서랍 아래 [저장] · [저장하고 만들기].
   쓸 화면 조각(app.css): .card2(묶음 카드) .row2(이름 · 설명 | 칸) .sw2(켜기 단추, aria-checked) .in2(입력 · 고르기)
   .seg .tg .hint .msg(.ok · .bad) .btn .btn.pri — 새 꼴을 만들기 전에 이것부터 */
const PANELS = window.PANELS = {};
const panelCall = ns => async (fn, ...a) => {
  const r = await API.p(ns, fn, a);
  if (!r || !r.ok) throw new Error(r?.err || "파이썬 쪽에서 실패했습니다");
  return r.v;
};
async function loadPanels() {
  const names = await API.panels() || [];
  await Promise.all(names.map(n => new Promise(ok => {
    const s = document.createElement("script"); s.src = `panels/${n}.js`; s.onload = s.onerror = ok; document.head.appendChild(s);
  })));
}
/* 설정 화면 — 왼쪽 탭(판 제목) · 오른쪽 내용 */
async function openSettings(name) {
  const tabs = Object.entries(PANELS).filter(([, p]) => p.group === "설정").sort((a, b) => (a[1].order || 500) - (b[1].order || 500));
  if (!tabs.length) { toast("설정 판이 아직 없습니다"); return; }
  const cur = name && PANELS[name] ? name : tabs[0][0];
  document.body.classList.add("set-on");
  $("set-tabs").innerHTML = tabs.map(([k, p]) => `<button class="${k === cur ? "on" : ""}" data-set="${esc(k)}">${esc(p.title)}</button>`).join("");
  const el = $("set-body");
  el.innerHTML = `<div class="hint">읽는 중…</div>`;
  try { const box = document.createElement("div"); box.className = "set-in"; await PANELS[cur].render(box, panelCall(cur)); el.replaceChildren(box); }
  catch (e) { el.innerHTML = `<div class="msg bad">${esc(e.message)}</div>`; }
}
function closeSettings() { document.body.classList.remove("set-on"); if (typeof loadEngine === "function") loadEngine(); }   // 설정에서 엔진을 바꿨을 수도
/* 옵션 서랍 — opt_<기능키> 판이 있으면 그 판을 서랍 안에 그린다. 돌려준 save 로 [저장] */
async function drawerPanel(key, el, start) {
  const p = PANELS["opt_" + key];
  if (!p) return null;
  el.innerHTML = `<div class="hint">읽는 중…</div>`;
  try { const box = document.createElement("div"); box.className = "set-in"; const r = await p.render(box, panelCall("opt_" + key), start); el.replaceChildren(box); return r || {}; }
  catch (e) { el.innerHTML = `<div class="msg bad">${esc(e.message)}</div>`; return null; }
}
document.addEventListener("click", e => {
  const t = e.target.closest("[data-set]"); if (t) { openSettings(t.dataset.set); return; }
  if (e.target.closest("#set-open")) openSettings();
  if (e.target.closest("#set-x")) closeSettings();
});
