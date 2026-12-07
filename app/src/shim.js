/* pywebview 흉내 — webui/static 을 한 줄도 고치지 않고 Tauri 위에 띄운다(Rust 판 1단계).
 *   window.pywebview.api.X(...a)  →  invoke('api', {name: 'X', args: a})   (Rust src/api.rs)
 *   Rust 가 내보내는 'ev' 이벤트      →  window.ui.ev(d)                    (파이썬 Api.ev 와 같은 꼴)
 *   .pywebview-drag-region 을 누르면 →  창 끌기(제목줄)
 * 화면이 다 옮겨지면(6단계) app.js 의 API 를 invoke 로 바로 바꾸고 이 파일은 지운다. */
(() => {
  const T = window.__TAURI__;
  if (!T || window.pywebview) return;
  const invoke = (name, args) => T.core.invoke("api", { name, args });
  const api = new Proxy({}, {
    get: (_, k) => (typeof k === "string" ? (...a) => invoke(k, a) : undefined),
  });
  window.pywebview = { api };
  T.event.listen("ev", e => { try { window.ui && window.ui.ev(e.payload); } catch (err) { console.error(err); } });
  const ready = () => window.dispatchEvent(new Event("pywebviewready"));
  // app.js 는 맨 끝에서 pywebview 가 있으면 바로 boot — 없을 때만 이 신호를 기다린다. 둘 다 맞게 문서가 다 읽힌 뒤 한 번
  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", ready, { once: true });
  else ready();
  document.addEventListener("mousedown", e => {
    if (e.button !== 0) return;
    const t = e.target;
    if (!(t instanceof Element) || !t.classList.contains("pywebview-drag-region")) return;   // 바탕만(안의 단추 · 칸은 그대로)
    if (e.detail === 2) invoke("maximize", []);
    else invoke("drag", []);
  });
})();
