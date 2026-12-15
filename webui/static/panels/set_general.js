"use strict";
/* 설정 › 일반 — 전역 옵션 · 곧 발효 특보 · 로고(옛 전체설정 [일반]). 파이썬 webui/panels/set_general.py */
PANELS.set_general = {
  title: "일반", group: "설정", order: 10,
  async render(el, call) {
    const K = window.KIT, d = await call("읽기");
    const opt = o => `<div class="row2"><div class="lab"><b>${esc(o.label)}</b><small>${esc(o.desc)}</small></div>${K.sw(o.on, `data-k="${esc(o.key)}"`, o.label)}</div>`
      + (o.key === "alert_valid_only" ? `<div class="row2 soon" style="padding-left:18px"><div class="lab"><b>└ 곧 발효 특보 포함</b>
          <small>17시 기준 보고서에 18시 발효분을 '발효 예정'으로 빼지 않고 현재 발효로 묶어 씁니다(본문 · 집계 · 지도 공통)</small></div>
          <input class="in2" id="g-soon" type="number" min="0" max="48" style="width:70px" value="${esc(d.soon_hours)}" aria-label="곧 발효 특보 — 몇 시간 이내"><span class="msg">시간 이내 (0=끔)</span></div>` : "");
    const th = document.documentElement.dataset.theme === "light" ? "light" : "";
    el.innerHTML = K.card("화면", "이 PC 에 기억 — 바로 바뀐다", `<div class="row2"><div class="lab"><b>밝기</b><small>런처 화면 색</small></div>
        <div class="seg" id="g-theme" role="radiogroup" aria-label="화면 밝기"><span role="radio" tabindex="0" data-t="" class="${th ? "" : "on"}" aria-checked="${!th}">어둡게</span><span role="radio" tabindex="0" data-t="light" class="${th ? "on" : ""}" aria-checked="${!!th}">밝게</span></div></div>`)
      + K.card("공통 옵션", "모든 보고서에 걸린다", d.opts.map(opt).join(""))
      + K.card("조판", "넘어간 글을 윗줄로 끌어올릴 때 줄일 수 있는 데까지 — 모든 보고서", `<div class="row2"><div class="lab"><b>장평 한도</b><small>50~100 — 작을수록 더 좁힌다</small></div>
          <input class="in2" id="g-fr" type="number" min="50" max="100" style="width:70px" value="${esc(d.fit_ratio ?? 85)}" aria-label="장평 한도(%)"><span class="msg">%</span></div>
          <div class="row2"><div class="lab"><b>자간 한도</b><small>-50~0 — 작을수록 더 붙인다</small></div>
          <input class="in2" id="g-fs" type="number" min="-50" max="0" style="width:70px" value="${esc(d.fit_spacing ?? -15)}" aria-label="자간 한도(%)"><span class="msg">%</span></div>
          <div class="hint">설정 파일(main_prefs.json)의 fit_min_ratio · fit_min_spacing 으로도 고칠 수 있습니다.</div>`)
      + K.card("로고", "[로고] 칸", `<div class="row2"><select class="in2" id="g-logo" style="flex:1" aria-label="로고">${d.logos.map(n => `<option ${n === d.logo ? "selected" : ""}>${esc(n)}</option>`).join("")}</select>
          <button class="btn" id="g-add">추가…</button></div>
          <div class="hint">서식에 [로고] 칸이 있는 보고서에 높이 ${esc(d.logo_h)}mm 로 넣습니다. 더한 그림은 PNG 로 바꿔 설정 폴더의 logos 에 둡니다.</div>`)
      + `<div class="row2"><span class="msg" id="g-msg"></span><span style="flex:1"></span><button class="btn pri" id="g-save">저장</button></div>`;
    K.bind(el);
    const q = s => el.querySelector(s);
    const pickTheme = b => { window.setTheme?.(b.dataset.t); q("#g-theme").querySelectorAll("span").forEach(x => { x.classList.toggle("on", x === b); x.setAttribute("aria-checked", x === b); }); };
    q("#g-theme").onclick = e => { const b = e.target.closest("[data-t]"); if (b) pickTheme(b); };
    q("#g-theme").onkeydown = e => { const b = e.target.closest("[data-t]"); if (b && (e.key === "Enter" || e.key === " ")) { e.preventDefault(); pickTheme(b); } };
    // '기준시각 유효 특보만'을 끄면 '곧 발효 포함'은 뜻이 없다 — 흐리게(옛 창과 같다)
    const sync = () => { const on = K.on(q('[data-k="alert_valid_only"]')); q("#g-soon").disabled = !on; q(".soon").style.opacity = on ? 1 : .45; };
    el.addEventListener("change", e => { if (e.target.matches('[data-k="alert_valid_only"]')) sync(); });
    sync();
    q("#g-add").onclick = async () => {
      const f = await API.pick_file("", ["그림 (*.png;*.jpg;*.jpeg;*.webp)"]);
      if (!f) return;
      try {
        const r = await call("로고추가", f);
        q("#g-logo").innerHTML = r.logos.map(n => `<option ${n === r.name ? "selected" : ""}>${esc(n)}</option>`).join("");
        K.msg(q("#g-msg"), true, `로고 '${r.name}' 을 더했습니다 — [저장]하면 씁니다`);
      } catch (e) { K.msg(q("#g-msg"), false, e.message); }
    };
    q("#g-save").onclick = () => K.busy(q("#g-save"), async () => {
      const opts = {};
      el.querySelectorAll(".sw2[data-k]").forEach(s => { opts[s.dataset.k] = K.on(s); });
      try { await call("저장", { opts, soon_hours: q("#g-soon").value, fit_ratio: q("#g-fr").value, fit_spacing: q("#g-fs").value, logo: q("#g-logo").value }); K.msg(q("#g-msg"), true, "저장했습니다"); }
      catch (e) { K.msg(q("#g-msg"), false, e.message); }
    });
  },
};
