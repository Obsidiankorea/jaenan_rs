"use strict";
/* 설정 판들이 같이 쓰는 작은 도구 — 판 render 안에서만 쓴다(판 파일들은 차례 없이 읽히므로 맨 위에서 KIT 를 부르지 않는다).
   PANELS 에 등록하지 않는다(판이 아니다). */
/* 판 안에서만 쓰는 꼴 — 고르는 칸(.seg · .tg)은 누를 수 있게 */
document.head.insertAdjacentHTML("beforeend", `<style>.set-in .seg span,.set-in .tg span{cursor:pointer}.set-in .ic:disabled{opacity:.3;cursor:default}.set-in code{font-family:var(--mono);font-size:12px}
.via-note{border:1px solid var(--line2);border-left:3px solid var(--warn);border-radius:8px;padding:7px 11px;font-size:12.5px;line-height:1.5;color:var(--ink2)}.via-note b{color:var(--ink)}
.set-in .seg.off span{cursor:default;opacity:.5}.set-in .seg.off span.on{opacity:.75}</style>`);
window.KIT = {
  /* 묶음 카드 */
  card: (title, sub, inner) => `<section class="card2"><h3>${title}${sub ? `<small>${sub}</small>` : ""}</h3>${inner}</section>`,
  /* 켜기 단추 — 누르면 aria-checked 가 바뀌고 change 가 올라간다(bind 한 뒤) */
  sw: (on, attrs = "", label = "") => `<button type="button" class="sw2" role="switch" aria-checked="${!!on}" ${attrs} ${label ? `aria-label="${esc(label)}"` : ""}></button>`,
  bind(el) {
    el.addEventListener("click", e => {
      const s = e.target.closest(".sw2");
      if (!s || s.disabled) return;
      s.setAttribute("aria-checked", s.getAttribute("aria-checked") !== "true");
      s.dispatchEvent(new Event("change", { bubbles: true }));
    });
  },
  on: s => s?.getAttribute("aria-checked") === "true",
  /* 알림 줄 — ok: true 초록 · false 빨강 · null 진행(파랑) · undefined 회색 */
  msg(e, ok, text) {
    if (!e) return;
    e.className = "msg" + (ok === true ? " ok" : ok === false ? " bad" : "");
    e.style.color = ok === null ? "var(--acc2)" : "";
    e.textContent = (ok === true ? "✓ " : ok === false ? "✗ " : ok === null ? "… " : "") + (text || "");
  },
  /* 당분간 서버 경유 안내 — text 는 앱이 준 글(source.rs VIA_SERVER_NOTE). 풀리면 null 이 와서 아무것도 안 그린다 */
  via: (text, more = "") => text ? `<div class="via-note" role="note"><b>${esc(text)}.</b>${more ? ` ${esc(more)}` : ""}</div>` : "",
  /* 버튼을 누르는 동안 막고, 끝나면 풀기 */
  async busy(btn, work) {
    if (btn) btn.disabled = true;
    try { return await work(); } finally { if (btn) btn.disabled = false; }
  },
  ask: text => window.confirm(text),
};
