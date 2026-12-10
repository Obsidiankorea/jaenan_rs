"use strict";
/* 웹 보고서 창 관리자 — 보고서 서버의 위키 관리자 계정(wiki_admins.json)으로 로그인하면 [서식 변경](서식 내려받기 · 고친 서식 올리기 ·
   원래 서식으로)이 보인다. PC 앱에는 없다(PC 는 이 PC 서식을 바로 고친다 — app/src/tpl.rs).
   열쇠는 이 브라우저에 두고(localStorage rep_admin, 30일), 관리자 일에만 인자로 붙인다(web.js → server/src/ui.rs). */
(() => {
  if (!document.documentElement.classList.contains("web")) return;
  const K = "rep_admin";
  const key = () => { try { return localStorage.getItem(K) || ""; } catch { return ""; } };
  const setKey = v => { try { v ? localStorage.setItem(K, v) : localStorage.removeItem(K); } catch {} };
  window.REP_ADMIN = { key, login: "" };
  const A = { must: false };
  const nav = $("adm-open"), dlg = $("radmv");
  nav.hidden = false;
  function show() {
    const on = !!REP_ADMIN.login;
    nav.classList.toggle("on", on);
    nav.querySelector(".lb").textContent = on ? `관리자 ${REP_ADMIN.login}` : "관리자";
    $("radm-l1").hidden = on; $("radm-l2").hidden = on; $("radm-l3").hidden = !A.must; $("radm-l4").hidden = !A.must;
    $("radm-go").hidden = on; $("radm-out").hidden = !on;
    $("radm-go").textContent = A.must ? "바꾸고 로그인" : "로그인";
    $("radm-p").innerHTML = on ? `<b>관리자 ${esc(REP_ADMIN.login)}</b>로 로그인돼 있습니다 — 보고서 옵션 서랍 위 [서식 변경]으로 이 서버가 쓰는 서식을 바꿀 수 있습니다.`
      : A.must ? "임시 비밀번호입니다 — 새 비밀번호를 정해야 관리자로 쓸 수 있습니다."
      : "관리자로 로그인하면 보고서 서식을 바꿀 수 있습니다(서식 내려받기 → 한글에서 고치기 → 고친 서식 올리기). 계정은 위키 관리자와 같습니다.";
  }
  const changed = () => { show(); if (window.S?.cur && typeof loadTpl === "function") loadTpl(S.cur); };
  API.rep_admin(key()).then(r => { REP_ADMIN.login = r?.login || ""; if (!REP_ADMIN.login) setKey(""); changed(); }).catch(() => {});
  const close = () => { dlg.hidden = true; nav.focus(); };
  nav.onclick = () => { dlg.hidden = false; A.must = false; show(); (REP_ADMIN.login ? $("radm-out") : $("radm-id")).focus(); };
  $("radm-x").onclick = close;
  dlg.onclick = e => { if (e.target === dlg) close(); };
  document.addEventListener("keydown", e => { if (e.key === "Escape" && !dlg.hidden) { e.stopImmediatePropagation(); close(); } }, true);
  $("radm-out").onclick = () => { setKey(""); REP_ADMIN.login = ""; changed(); close(); toast("관리자 로그아웃", 3000); };
  $("radm-f").onsubmit = async e => {
    e.preventDefault();
    const m = $("radm-msg"), id = $("radm-id").value.trim(), pw = $("radm-pw").value;
    m.textContent = "";
    if (!id || !pw) { m.textContent = "아이디와 비밀번호를 넣어 주세요"; return; }
    let r;
    $("radm-go").disabled = true;
    if (A.must) {
      const n1 = $("radm-n1").value;
      if (n1.length < 8) { m.textContent = "새 비밀번호는 8자 이상"; $("radm-go").disabled = false; return; }
      if (n1 !== $("radm-n2").value) { m.textContent = "두 번 넣은 새 비밀번호가 다릅니다"; $("radm-go").disabled = false; return; }
      r = await API.rep_admin_passwd(id, pw, n1).catch(e => ({ ok: false, err: e.message }));
    } else r = await API.rep_admin_login(id, pw).catch(e => ({ ok: false, err: e.message }));
    $("radm-go").disabled = false;
    if (!r?.ok) { m.textContent = r?.err || "로그인하지 못했습니다"; return; }
    if (r.must_change) { A.must = true; show(); m.textContent = ""; $("radm-n1").focus(); return; }
    setKey(r.token || ""); REP_ADMIN.login = r.login || id; A.must = false;
    for (const k of ["radm-pw", "radm-n1", "radm-n2"]) $(k).value = "";
    changed(); close();
    toast(`<b>✓</b> 관리자 ${esc(REP_ADMIN.login)} — 보고서 옵션 서랍 위 [서식 변경]이 열렸습니다`, 5000);
  };
})();
