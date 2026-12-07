"use strict";
/* 보고서 서버 화면 /ui/source.html — 설정 판 panels/set_source.js 를 서버 API 로 띄운다(PC 앱은 Rust panels.rs 가 같은 call 을 받는다).
   call("읽기")  → GET  /api/data-source        (서버 답을 판이 읽는 꼴로)
   call("저장")  → PUT  /api/data-source {mode} (지도 서버 주소 · 열쇠는 NAS 의 api_keys.txt — 화면에서 못 고친다)
   call("확인")  → POST /api/data-source/check
   토큰은 ?token= 또는 처음에 묻고 이 브라우저(sessionStorage)에만 둔다. */
const esc = s => String(s ?? "").replace(/[&<>"]/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c]));
const PANELS = window.PANELS = {};
(() => {
  const keep = k => { try { return sessionStorage.getItem(k); } catch { return null; } };
  const put = (k, v) => { try { sessionStorage.setItem(k, v); } catch { /* 저장 못 해도 이번엔 된다 */ } };
  const u = new URL(location.href);
  let token = u.searchParams.get("token") || keep("gn-report-token") || "";
  if (u.searchParams.has("token")) { put("gn-report-token", token); u.searchParams.delete("token"); history.replaceState(null, "", u); }
  const api = async (method, path, body) => {
    if (!token) { token = (window.prompt("보고서 서버 토큰") || "").trim(); put("gn-report-token", token); }
    const r = await fetch(path, { method, headers: { Authorization: `Bearer ${token}`, "Content-Type": "application/json" }, body: body && JSON.stringify(body), cache: "no-store" });
    const v = await r.json().catch(() => ({}));
    if (r.status === 401) { token = ""; put("gn-report-token", ""); }
    if (!r.ok || v.ok === false) throw new Error(v.error || `서버 ${r.status}`);
    return v;
  };
  const call = async (fn, a) => {
    if (fn === "읽기") {
      const v = await api("GET", "/api/data-source");
      return { mode: v.mode, modes: v.modes, gn_url: v.server?.url || "", gn_url_default: "", key_set: !!v.server?.key_set, kma_key_set: !!v.kma?.key_set, status: v, editable: false, parallel: v.parallel };
    }
    if (fn === "저장") {
      const v = await api("PUT", "/api/data-source", { mode: a.mode, parallel: a.parallel });
      return v.warn ? `저장됨 — 단, ${v.warn}` : `저장됨 — ${v.mode_label}`;
    }
    if (fn === "확인") return api("POST", "/api/data-source/check");
    throw new Error(`모르는 일: ${fn}`);
  };
  const load = src => new Promise((ok, bad) => { const s = document.createElement("script"); s.src = src; s.onload = ok; s.onerror = bad; document.head.appendChild(s); });
  const draw = async () => {
    const box = document.getElementById("box");
    try {
      await load("panels/_kit.js");
      await load("panels/set_source.js");
      const el = document.createElement("div"); el.className = "set-in";
      await PANELS.set_source.render(el, call);
      box.replaceChildren(el);
    } catch (e) { box.innerHTML = `<div class="msg bad">${esc(e.message || "못 읽었습니다")}</div>`; }
  };
  draw();
})();
