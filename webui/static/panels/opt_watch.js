"use strict";
/* 감시모드 판 — 옛 런처 상태판(켜기 · 지금 조회 · 신호등 표 · 로그) + [감시 설정] 창. 파이썬 webui/panels/opt_watch.py.
   window.watchAlert — 감시 엔진이 경보창(시우량 기준 초과 · 특보 변경)을 띄울 때 파이썬이 부른다(판이 닫혀 있어도). */
(() => {
const ST = `<style>
.wt-cells{display:grid;grid-template-columns:auto auto 1fr;border:1px solid var(--line);border-radius:10px;overflow:hidden}
.wt-cells>*{padding:6px 8px;border-bottom:1px solid var(--line);font-size:12.5px}
.wt-cells b{background:var(--panel2)} .wt-cells i{width:12px;height:12px;border-radius:50%;display:inline-block;margin-top:3px}
.wt pre{margin:0;max-height:180px;overflow:auto;font:11px/1.5 var(--mono);color:var(--ink3);white-space:pre-wrap;background:var(--panel2);border-radius:8px;padding:8px}
.wt .em-row{display:flex;flex-wrap:wrap;align-items:center;gap:6px 8px;font-size:13px}
.wt .em-row label{color:var(--ink2)} .wt input.in2{width:70px}
.wt .rooms span{display:inline-flex;align-items:center;gap:6px;border:1px solid var(--line2);border-radius:12px;padding:2px 4px 2px 10px;font-size:12px;margin:2px 4px 0 0}
.wt .rooms button{border:0;background:none;color:var(--bad);cursor:pointer}
.wt .seg span{cursor:pointer} .wt .off{opacity:.4;pointer-events:none}
.wt-al{position:fixed;inset:0;z-index:60;background:rgba(5,8,12,.6);display:grid;place-items:center}
.wt-al .box{background:var(--panel);border:1px solid var(--bad);border-radius:14px;padding:18px 20px;display:grid;gap:8px;max-width:620px;box-shadow:0 20px 60px rgba(0,0,0,.5)}
.wt-al h3{margin:0;color:var(--bad);font-size:17px} .wt-al .ln{font-size:13.5px} .wt-al .ln.new{color:var(--bad)} .wt-al .ln.chg{color:var(--acc2)}
</style>`;

/* 경보창 — 파이썬(감시 시계)이 부른다. 고른 답은 opt_watch.알림답 으로 */
window.watchAlert = d => {
  const ov = document.createElement("div"); ov.className = "wt-al";
  if (!document.getElementById("wt-st")) { const s = document.createElement("div"); s.id = "wt-st"; s.innerHTML = ST; document.body.appendChild(s); }
  ov.innerHTML = `<div class="box" role="alertdialog" aria-label="${esc(d.title)}"><h3>${esc(d.title)}</h3>
    ${d.lines.map(l => `<div class="ln ${l.startsWith("[신규]") ? "new" : l.startsWith("[변경]") ? "chg" : ""}">${esc(l)}</div>`).join("")}
    <div class="hint">${esc(d.foot || "")}</div>
    <div class="em-row" style="display:flex;gap:6px;margin-top:6px">${d.buttons.map(([k, t], i) => `<button class="btn${i ? "" : " pri"}" data-a="${k}">${esc(t)}</button>`).join("")}</div></div>`;
  document.body.appendChild(ov);
  ov.querySelector("button")?.focus();
  ov.onclick = e => {
    const b = e.target.closest("[data-a]"); if (!b) return;
    ov.remove();
    panelCall("opt_watch")("알림답", d.id, b.dataset.a).catch(x => toast(esc(x.message)));
  };
};

PANELS.opt_watch = {
  title: "감시모드",
  async render(el, call) {
    const D = await call("읽기");
    const v = structuredClone(D.v);
    let st = D.state, rooms = [];
    const q = s => el.querySelector(s), E = s => esc(s);
    const num = (k, unit) => `<div class="em-row"><input class="in2" data-k="${k}" value="${E(v[k])}" aria-label="${k}"><label>${E(unit)}</label></div>`;
    const sw = (k, t, d = "") => `<div class="row2"><div class="lab"><b>${E(t)}</b>${d ? `<small>${E(d)}</small>` : ""}</div><button class="sw2" data-sw="${k}" role="switch" aria-checked="${!!v[k]}" aria-label="${E(t)}"></button></div>`;
    const fld = (label, k, unit, hint = "") => `<div class="row2"><div class="lab"><b>${E(label)}</b>${hint ? `<small>${E(hint)}</small>` : ""}</div>${num(k, unit)}</div>`;

    el.innerHTML = ST + `<div class="wt set-in">
      <div class="card2"><h3>지금 <small id="wt-l1"></small></h3>
        <div class="row2"><div class="lab"><b>감시모드</b><small>켜 두면 초단기예측 시우량 · 기상특보를 감시해 알립니다</small></div><button class="sw2" id="wt-on" role="switch" aria-label="감시모드"></button></div>
        <div class="em-row"><button class="btn" id="wt-now">지금 조회</button><span class="hint">주기를 기다리지 않고 최신 발표분을 바로 읽습니다(꺼져 있어도)</span></div>
        <div class="wt-cells" id="wt-cells"></div><div class="hint" id="wt-l2"></div>
        <details><summary class="hint" style="cursor:pointer">감시 로그</summary><pre id="wt-log"></pre></details></div>
      <div class="card2"><h3>① 시우량 감시 <small>초단기예측</small></h3>
        ${sw("watch_rain_on", "초단기예측을 조회해 시우량 급증을 알리기", "끄면 특보만 감시합니다")}
        <div data-on="watch_rain_on">
        ${fld("감지 시작", "watch_offset_min", "분 (발표시각 + 이만큼 뒤부터)", "예) 11분 → :31에 :20 발표분을 찾음 / 21분 → :31에 :10 발표분")}
        ${fld("재확인 주기", "watch_probe_min", "분 (아직 안 나왔을 때)")}
        ${fld("최대 대기", "watch_max_wait_min", "분 (넘으면 최신분으로 진행)")}
        ${fld("경보 기준 시우량", "watch_threshold_mm", "mm")}
        ${fld("재알림 상승폭", "watch_repeat_step_mm", "mm 더 올랐을 때만", "예) 기준 30mm · 상승폭 10mm → 30에서 한 번, 그 뒤엔 40 · 50…에서만")}
        ${fld("예측 조회 범위", "watch_hours", "시간 (최대 6)")}</div></div>
      <div class="card2"><h3>② 기상특보 감시</h3>
        ${sw("watch_wrn_on", "새 특보 발표 · 변경 · 해제를 감시하고 알리기", "예비특보 포함")}
        <div data-on="watch_wrn_on">${fld("특보 확인 주기", "watch_wrn_min", "분", "켠 직후 한 번은 기준만 잡고 알리지 않습니다(그때 발효 중인 걸 전부 '신규'로 쏟지 않으려고).")}</div></div>
      <div class="card2"><h3>③ 텔레그램 전송 <small>특보 변경 시</small></h3>
        ${sw("watch_telegram_on", "특보가 바뀌면 텔레그램으로 보내기")}
        <div data-on="watch_telegram_on">${sw("watch_telegram_photo", "특보 지도 이미지도 함께 보내기")}</div>
        <div class="em-row"><button class="btn" id="wt-tg">테스트 전송</button><span class="msg" id="wt-tgs"></span></div></div>
      <div class="card2"><h3>④ 카카오톡 전송 <small>특보 변경 시</small></h3>
        ${sw("watch_kakao_on", "특보가 바뀌면 카카오톡 방으로 보내기")}
        <div data-on="watch_kakao_on">${sw("watch_kakao_photo", "특보 지도 이미지도 함께 보내기")}
        <div class="em-row"><label>보낼 방</label><input class="in2" id="wt-room" list="wt-rooms" style="width:200px" aria-label="보낼 방"><datalist id="wt-rooms"></datalist><button class="btn" id="wt-add">추가</button><button class="btn" id="wt-ref">열린 방 새로고침</button></div>
        <div class="rooms" id="wt-list"></div>
        <div class="hint">그 방은 <b>별도 창으로 열려 있어야</b> 합니다(방을 더블클릭하면 뜨는 창). 카톡은 공개 전송 API가 없어 창에 붙여넣기 + Enter로 보냅니다.</div></div></div>
      <div class="card2"><h3>알림 방식 <small>①② 공통</small></h3>
        <div class="seg" data-seg="watch_action" style="display:grid">${D.actions.map(([k, t]) => `<span data-v="${k}" class="${v.watch_action === k ? "on" : ""}" tabindex="0">${E(t)}</span>`).join("")}</div>
        ${sw("watch_sound", "경보음 울리기")}
        <div class="em-row"><button class="btn" id="wt-snd">소리 확인</button></div></div></div>`;

    const tgShow = t => { const m = q("#wt-tgs"); m.textContent = t.text; m.className = "msg " + (t.ok ? "ok" : "bad"); };
    tgShow(D.tg);
    const sync = () => el.querySelectorAll("[data-on]").forEach(e => e.classList.toggle("off", !v[e.dataset.on]));
    const drawRooms = () => {
      const r = v.watch_kakao_rooms || [];
      q("#wt-list").innerHTML = r.length ? r.map(x => `<span>${E(x)}<button data-del="${E(x)}" aria-label="${E(x)} 빼기">✕</button></span>`).join("") : `<span class="hint" style="border:0">(아직 없음 — 위에서 고르고 [추가])</span>`;
    };
    function drawState() {
      q("#wt-on").setAttribute("aria-checked", !!st.on);
      const l1 = q("#wt-l1"); l1.textContent = st.l1 || ""; l1.style.color = st.color && st.color !== "#333" ? st.color : "";
      q("#wt-l2").textContent = st.l2 || "";
      const c = st.cells || {};
      q("#wt-cells").innerHTML = [["rain", "시우량"], ["wrn", "기상특보"]].map(([k, t]) => `<b>${t}</b><span><i style="background:${st.dots?.[c[k]?.dot || "none"] || "#c8ced4"}"></i></span><span style="color:${c[k]?.color && c[k].color !== "#333" ? c[k].color : "inherit"}">${E(c[k]?.main || "꺼짐")}</span>`).join("");
      const lg = q("#wt-log"); lg.textContent = (st.log || []).map(([t, s]) => `${t}  ${s}`).join("\n"); lg.scrollTop = lg.scrollHeight;
    }
    async function rooms_() { rooms = await call("카톡방들").catch(() => []); q("#wt-rooms").innerHTML = rooms.map(r => `<option value="${E(r)}">`).join(""); if (rooms.length && !q("#wt-room").value) q("#wt-room").value = rooms[0]; }

    el.addEventListener("click", async e => {
      const t = e.target;
      const s = t.closest("[data-sw]"); if (s) { v[s.dataset.sw] = !v[s.dataset.sw]; s.setAttribute("aria-checked", v[s.dataset.sw]); sync(); return; }
      const sg = t.closest("[data-seg] [data-v]"); if (sg) { v.watch_action = sg.dataset.v; el.querySelectorAll('[data-seg="watch_action"] [data-v]').forEach(x => x.classList.toggle("on", x === sg)); return; }
      const del = t.closest("[data-del]"); if (del) { v.watch_kakao_rooms = v.watch_kakao_rooms.filter(r => r !== del.dataset.del); drawRooms(); return; }
      if (t.closest("#wt-add")) { const r = q("#wt-room").value.trim(); if (r && !v.watch_kakao_rooms.includes(r)) { v.watch_kakao_rooms = [...v.watch_kakao_rooms, r]; drawRooms(); } return; }
      if (t.closest("#wt-ref")) { rooms_(); return; }
      if (t.closest("#wt-snd")) { call("소리"); return; }
      if (t.closest("#wt-tg")) { q("#wt-tgs").textContent = "전송 중…"; try { const r = await call("텔레그램시험"); tgShow(r.tg); toast(`<b style="color:${r.ok ? "var(--ok)" : "var(--warn)"}">텔레그램</b> ${E(r.msg)}`, 6000); } catch (x) { tgShow({ text: x.message, ok: false }); } return; }
      if (t.closest("#wt-on")) { st = await call("켜기", !st.on); drawState(); return; }
      if (t.closest("#wt-now")) { q("#wt-now").disabled = true; try { st = await call("지금조회"); drawState(); } catch (x) { toast(E(x.message)); } q("#wt-now").disabled = false; }
    });
    el.addEventListener("input", e => { const k = e.target.dataset.k; if (k) v[k] = e.target.value; });
    sync(); drawRooms(); drawState(); rooms_();
    const poll = setInterval(async () => { if (!el.isConnected) { if (el.dataset.seen) clearInterval(poll); return; } el.dataset.seen = 1; try { st = await call("상태"); drawState(); } catch {} }, 2000);
    return { save: async () => { const msg = await call("저장", v); toast(`<b>✓</b> ${E(msg)}`); } };
  },
};
})();
