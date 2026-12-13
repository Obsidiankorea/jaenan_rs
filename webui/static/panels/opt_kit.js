"use strict";
/* 옵션 서랍 판(opt_*)이 같이 쓰는 조각 — 칸마다 data-k(prefs 키)를 달고, OPT.read(el) 로 {키: 값} 을 모은다.
   켜기 단추(.sw2) = true/false · 라디오 = 고른 value · 여러 고르기(.tg[data-multi]) = [값…] · 입력/고르기 = 글자 */
window.OPT = {
  /* 기준 일시(왼쪽 위) — 'YYYY-MM-DDTHH:MM' → Date */
  base() { const v = document.getElementById("dt")?.value; const d = v ? new Date(v) : new Date(); return isNaN(d) ? new Date() : d; },
  /* 일일상황보고 기준 — 기준 일시 앞의 가장 가까운 06:00(기온 · 강수량 · 다우지점은 06시 자료) */
  base6() { const d = OPT.base(); if (d.getHours() < 6) d.setDate(d.getDate() - 1); d.setHours(6, 0, 0, 0); return d; },
  ymdh(d, mm) { const p = n => String(n).padStart(2, "0"); return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())} ${p(d.getHours())}${mm ? ":" + p(d.getMinutes()) : ""}`; },
  /* 끝에서 (days-1)일 앞 00시 — 옛 ⚙ '빠른 설정'(_기간채우기)과 같다 */
  daysStart(days, mm) { const d = OPT.base(); d.setDate(d.getDate() - Math.max(1, +days) + 1); d.setHours(0, 0, 0, 0); return OPT.ymdh(d, mm); },
  /* 설명(.hint · 항목 밑 작은 글)은 감추고 제목 줄 ⓘ 로 펼친다 */
  card: (t, sub, body) => `<section class="card2"><h3>${esc(t)}${sub ? ` <small>${esc(sub)}</small>` : ""}${/class="hint"|<small>/.test(body) ? `<button type="button" class="oi" aria-expanded="false" title="설명" aria-label="${esc(t)} 설명">i</button>` : ""}</h3>${body}</section>`,
  hint: t => `<div class="hint">${esc(t)}</div>`,
  /* 판 읽기가 준 경고(d.warn — 지금은 Rust 판만: 아직 따르지 않는 스방 선택). 없으면 빈 글 */
  warn: t => t ? `<div class="msg bad" role="note">⚠ ${esc(t)}</div>` : "",
  sw: (k, on, t, d = "") => `<div class="row2"><div class="lab"><b>${esc(t)}</b>${d ? `<small>${esc(d)}</small>` : ""}</div><button type="button" class="sw2" role="switch" data-k="${k}" aria-checked="${!!on}" aria-label="${esc(t)}"></button></div>`,
  radio: (k, cur, items) => items.map(([v, t, d]) => `<label class="row2 rad"><input type="radio" name="opt-${k}" data-k="${k}" value="${esc(v)}" ${String(cur) === String(v) ? "checked" : ""}><span class="lab"><b>${esc(t)}</b>${d ? `<small>${esc(d)}</small>` : ""}</span></label>`).join(""),
  inp: (k, val, { type = "text", w = 90, min, max, ph = "", list = "", label = "" } = {}) =>
    `<input class="in2" data-k="${k}" type="${type}" value="${esc(val ?? "")}" style="width:${w}px"${min != null ? ` min="${min}"` : ""}${max != null ? ` max="${max}"` : ""} placeholder="${esc(ph)}"${list ? ` list="${list}"` : ""} aria-label="${esc(label || k)}">`,
  sel: (k, cur, items, w = 160, label = "") => `<select class="in2" data-k="${k}" style="width:${w}px" aria-label="${esc(label || k)}">${items.map(([v, t]) => `<option value="${esc(v)}" ${String(cur) === String(v) ? "selected" : ""}>${esc(t)}</option>`).join("")}</select>`,
  tags: (k, cur, items) => `<div class="tg" data-k="${k}" data-multi="1">${items.map(([v, t]) => { const on = cur.includes(v); return `<span data-v="${esc(v)}" class="${on ? "on" : ""}" role="checkbox" aria-checked="${on}" tabindex="0">${esc(t)}</span>`; }).join("")}</div>`,
  line: (...parts) => `<div class="row2 oline">${parts.join("")}</div>`,
  txt: t => `<span class="otxt">${esc(t)}</span>`,
  read(el) {
    const o = {};
    el.querySelectorAll("[data-k]").forEach(e => {
      const k = e.dataset.k;
      if (e.classList.contains("sw2")) o[k] = e.getAttribute("aria-checked") === "true";
      else if (e.type === "radio") { if (e.checked) o[k] = e.value; }
      else if (e.dataset.multi) o[k] = [...e.querySelectorAll("span.on")].map(x => x.dataset.v);
      else o[k] = e.value;
    });
    return o;
  },
  val: (el, k) => OPT.read(el)[k],
  set(el, k, v) { const e = el.querySelector(`[data-k="${k}"]:not([type=radio])`); if (e) { e.value = v; e.dispatchEvent(new Event("input", { bubbles: true })); } },
  /* 켜기 단추 · 여러 고르기 — 누르기 · 키보드(Enter · 빈칸) */
  wire(el, onChange) {
    const flip = t => {
      const s = t.closest(".sw2"); if (s) { s.setAttribute("aria-checked", s.getAttribute("aria-checked") !== "true"); return true; }
      const g = t.closest(".tg[data-multi] span"); if (g) { g.classList.toggle("on"); g.setAttribute("aria-checked", g.classList.contains("on")); return true; }
      return false;
    };
    el.addEventListener("click", e => { if (flip(e.target)) onChange?.(); });
    el.addEventListener("keydown", e => { if ((e.key === "Enter" || e.key === " ") && e.target.matches(".tg[data-multi] span")) { e.preventDefault(); if (flip(e.target)) onChange?.(); } });
    el.addEventListener("change", () => onChange?.());
    el.addEventListener("input", () => onChange?.());
  },
  /* 흐리게(옛 창 state='disabled') */
  dim(nodes, off) { nodes.forEach(n => { n.toggleAttribute("disabled", off); n.closest(".row2")?.classList.toggle("off", off); }); },
};
/* 판 전용 꼴 — 서랍 폭(440px)에 맞게 촘촘히. app.css 는 고치지 않는다 */
(() => {
  const s = document.createElement("style");
  s.textContent = `.set-in .row2.rad{cursor:pointer;align-items:flex-start}.set-in .row2.rad input{margin-top:3px}
.set-in .row2.oline{flex-wrap:wrap;gap:6px 8px}.set-in .otxt{font-size:12.5px;color:var(--ink2)}
.set-in .card2:not(.showi) .hint,.set-in .card2:not(.showi) .lab small{display:none}.set-in .card2>h3{display:flex;align-items:center;gap:6px}.set-in .card2 .oi{margin-left:auto;width:20px;height:20px;border-radius:50%;border:1px solid var(--line2);background:none;color:var(--ink3);font:italic 600 12px/1 serif;cursor:pointer;padding:0}.set-in .card2.showi .oi{color:var(--acc,#2f8cff);border-color:currentColor}.set-in .rads{display:flex;flex-wrap:wrap;gap:0 14px}.set-in .rads .row2.rad{padding:2px 0}.set-in .row2.off{opacity:.45}.set-in .card2 .tg span{cursor:pointer}
.ocrop{position:fixed;inset:0;z-index:50;background:rgba(5,8,12,.6);display:grid;place-items:center}
.ocrop .box{background:var(--panel);border:1px solid var(--line2);border-radius:14px;padding:14px 16px;display:grid;gap:10px;box-shadow:0 30px 80px rgba(0,0,0,.5)}
.ocrop .wrap{display:flex;gap:12px;align-items:flex-start}
.ocrop .map{position:relative;width:515px;height:500px;background:var(--panel2);border:1px solid var(--line2);cursor:crosshair;user-select:none}
.ocrop .map img{position:absolute;inset:0;width:515px;height:500px;pointer-events:none}
.ocrop .map .r{position:absolute;border:2px solid #ff4d4d;pointer-events:none}.ocrop .map .d{position:absolute;border:2px dashed #2f8cff;pointer-events:none}
.ocrop .map .m{position:absolute;inset:0;display:grid;place-items:center;color:var(--ink3);font-size:13px;text-align:center}
.ocrop .pv{width:300px;display:grid;gap:6px}.ocrop .pv .msg{white-space:pre-line}.ocrop .pv img{max-width:300px;max-height:300px;border:1px solid var(--line2);background:var(--panel2)}
.ocrop .foot{display:flex;gap:8px;justify-content:flex-end}`;
  document.head.appendChild(s);
  document.addEventListener("click", e => {
    const b = e.target.closest(".card2 .oi"); if (!b) return;
    const on = b.closest(".card2").classList.toggle("showi"); b.setAttribute("aria-expanded", String(on));
  });
})();
