/* 웹 입구 — 이 화면(webui/static)을 PC 앱이 아닌 브라우저로 띄울 때(보고서 서버 /ui/ · gisang.day 보고서 창).
 *   window.pywebview.api.X(...a)  →  POST <뿌리>/api/ui/X  본문 = a        (Rust server/src/ui.rs — 카드 · 작업 이름 · 특보 목록은 PC 와 같은 jaenan-ui)
 *   서버 진행 소식(GET <뿌리>/api/ui/ev)  →  window.ui.ev(d)              (PC 의 Tauri 'ev' 와 같은 꼴, 1초마다)
 * <뿌리> = 이 문서 주소에서 '/ui/' 앞까지 — 보고서 서버에 바로 열면 '/', gisang.day 가 '/rep/' 로 중계하면 '/rep/'.
 * 브라우저가 스스로 하는 것(주소 열기 · 글 복사 · 받은 파일 내려받기)은 서버를 부르지 않는다.
 * PC 앱(Tauri — shim.js)이면 아무것도 하지 않는다. 앱 화면 파일만 열어 본 미리보기(file://)도 그대로(app.js 가짜 자료). */
(() => {
  if (window.__TAURI__ || window.pywebview || location.protocol === "file:") return;
  const i = location.pathname.indexOf("/ui/");
  if (i < 0) return;
  const ROOT = location.pathname.slice(0, i + 1);
  document.documentElement.classList.add("web");
  const post = async (name, args) => {
    const r = await fetch(`${ROOT}api/ui/${encodeURIComponent(name)}`, {
      method: "POST", credentials: "same-origin", headers: { "Content-Type": "application/json" }, body: JSON.stringify(args),
    });
    if (r.status === 401) throw new Error("보고서 서버 로그인이 필요합니다");
    const j = await r.json().catch(() => null);
    if (!j) throw new Error(`보고서 서버 답이 이상합니다(${r.status})`);
    if (!j.ok) throw new Error(j.err || j.error || "실패");
    return j.v;
  };
  // 받은 파일 — 서버가 준 'files/…' 를 내려받는다(PC 는 그 자리에서 한글로 연다)
  const download = p => {
    const a = document.createElement("a");
    a.href = /^https?:|^\//.test(p) ? p : ROOT + p;
    a.download = "";
    document.body.appendChild(a); a.click(); a.remove();
    return true;
  };
  const LOCAL = {
    open_url: u => !!window.open(u, "_blank", "noopener"),
    open_file: download,
    copy_text: t => navigator.clipboard?.writeText(t).then(() => true, () => false) ?? false,
    minimize: () => false, maximize: () => false, close: () => false, drag: () => false,
  };
  // 서식 변경 — 관리자 열쇠(rep_admin.js)나 이 창에 넣은 핀번호(app.js tplPin)를 인자로 붙인다(중계가 머리글을 넘기지 않아서)
  const ak = () => window.REP_ADMIN?.key() || (window.TPL_PIN?.get() ? "pin:" + TPL_PIN.get() : "");
  LOCAL.tpl_pin = p => post("tpl_pin", ["pin:" + p]);
  LOCAL.templates = k => post("templates", [k, ak()]);
  LOCAL.reset_template = k => post("reset_template", [k, ak()]);
  LOCAL.tpl_get = k => post("tpl_get", [k, ak()]);
  LOCAL.tpl_put = (k, i, n, b64) => post("tpl_put", [k, ak(), i, n, b64]);
  // 서버 하나를 여러 사람이 같이 쓴다 — 내가 건 작업(run 이 돌려준 번호)의 소식만 화면에
  const MINE = new Set();
  LOCAL.run = (...a) => post("run", a).then(id => { MINE.add(id); return id; });
  // [로그] · [자료 기준] — 서버는 여러 사람이 같이 써서 기록을 내주지 않는다. 이 창에서 만든 것만 이 창이 기억한다(새로 고치면 비운다)
  const LOGS = new Map(), stamp = () => { const t = new Date(); return new Date(t - t.getTimezoneOffset() * 6e4).toISOString().slice(0, 19).replace("T", " "); };
  const keep = d => {
    const l = LOGS.get(d.id) || { file: String(d.id), name: "", start: stamp(), state: "run", took: null, basis: [], warn: [], lines: [] };
    LOGS.set(d.id, l);
    if (d.name) l.name = d.name;
    if (d.t === "log") l.lines.push(`${stamp().slice(11)} ${d.text}`);
    if (!d.state) return;
    Object.assign(l, { state: d.state, took: d.took ?? l.took, basis: d.basis || l.basis, warn: d.warns || l.warn, text: d.text || "" });
    if (d.state === "done" || d.state === "fail") d.log = l.file;   // 열어 둔 창을 다시 그리게(app.js)
  };
  LOCAL.job_logs = () => [...LOGS.values()].reverse().map(({ lines, ...l }) => l);
  LOCAL.job_log = n => LOGS.get(+n)?.lines.join("\n") || "";
  const api = new Proxy({}, {
    get: (_, k) => (typeof k !== "string" ? undefined : (...a) => (LOCAL[k] ? Promise.resolve(LOCAL[k](...a)) : post(k, a))),
  });
  window.pywebview = { api };
  // 진행 소식 — 처음엔 지금 번호만 받고, 그 뒤 것만 화면에
  let after = null, wait = 1000, HOLD = [];
  const poll = async () => {
    try {
      const r = await fetch(`${ROOT}api/ui/ev${after == null ? "" : `?after=${after}`}`, { credentials: "same-origin" });
      const j = r.ok ? await r.json() : null;
      if (j?.ok) {
        // run 의 답보다 소식이 먼저 올 수 있다 — 모르는 번호는 3초 들고 있다가 다시 본다
        const now = Date.now(), all = HOLD.concat(after == null ? [] : j.ev.map(d => ({ d, t: now })));
        HOLD = [];
        for (const x of all) {
          if (MINE.has(x.d.id)) { try { keep(x.d); window.ui && window.ui.ev(x.d); } catch (e) { console.error(e); } }
          else if (now - x.t < 3000) HOLD.push(x);
        }
        after = j.n; wait = 1000;
      } else wait = Math.min(wait * 2, 15000);
    } catch { wait = Math.min(wait * 2, 15000); }
    setTimeout(poll, document.hidden ? Math.max(wait, 5000) : wait);
  };
  poll();
  // 테마 — gisang.day(모니터링) 테마를 따른다. 보고서 창(iframe)이면 바깥 화면의 data-theme, 따로 열었으면 같은 곳의 gn-theme.
  // 모니터링은 어둡게 · 회색 · 밝게, 이 화면은 어둡게("") · 밝게 — 회색은 어둡게로. 웹에서는 이 화면의 테마 고르기(설정 판)가 없다
  const outer = () => { try { return window.parent !== window ? window.parent.document.documentElement : null; } catch { return null; } };
  const theme = () => {
    let t = outer()?.dataset.theme;
    if (!t) { try { t = localStorage.getItem("gn-theme"); } catch {} }
    document.documentElement.dataset.theme = t === "light" ? "light" : "";
  };
  theme();
  document.addEventListener("DOMContentLoaded", theme, { once: true });   // app.js 가 저장해 둔 PC 테마로 덮은 뒤 다시
  if (outer()) new MutationObserver(theme).observe(outer(), { attributes: true, attributeFilter: ["data-theme"] });
  window.addEventListener("storage", e => { if (e.key === "gn-theme") theme(); });
  const ready = () => window.dispatchEvent(new Event("pywebviewready"));
  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", ready, { once: true });
  else ready();
})();
