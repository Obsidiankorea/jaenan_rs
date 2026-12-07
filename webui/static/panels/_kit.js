"use strict";
/* 설정 판들이 같이 쓰는 작은 도구 — 판 render 안에서만 쓴다(판 파일들은 차례 없이 읽히므로 맨 위에서 KIT 를 부르지 않는다).
   PANELS 에 등록하지 않는다(판이 아니다). */
/* 판 안에서만 쓰는 꼴 — 고르는 칸(.seg · .tg)은 누를 수 있게 */
document.head.insertAdjacentHTML("beforeend", `<style>.set-in .seg span,.set-in .tg span{cursor:pointer}.set-in .ic:disabled{opacity:.3;cursor:default}.set-in code{font-family:var(--mono);font-size:12px}</style>`);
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
  /* 버튼을 누르는 동안 막고, 끝나면 풀기 */
  async busy(btn, work) {
    if (btn) btn.disabled = true;
    try { return await work(); } finally { if (btn) btn.disabled = false; }
  },
  ask: text => window.confirm(text),
};
