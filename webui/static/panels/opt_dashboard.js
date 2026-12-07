"use strict";
/* 대시보드 판 — 옛 런처 대시보드 줄([실황|데모] · 켜기 스위치 · 신호등)과 ⚙ 설정(띄울 곳 · 서버 주소 · 연결 확인). 파이썬 webui/panels/opt_dashboard.py */
PANELS.opt_dashboard = {
  title: "대시보드",
  async render(el, call) {
    const D = await call("읽기");
    let kma = D.kma, bj = D.bangjae, st = D.state;
    const q = s => el.querySelector(s), E = s => esc(s);
    const DOT = { none: "#c8ced4", green: "#2e9b3a", yellow: "#e8b100", red: "#e03131" };
    el.innerHTML = `<div class="set-in">
      <div class="card2"><h3>지금 <small>런처를 켤 때는 늘 꺼짐</small></h3>
        <div class="row2"><span id="db-dot" style="width:12px;height:12px;border-radius:50%;flex:none"></span><div class="lab"><b id="db-txt"></b><small id="db-msg"></small></div>
          <button class="sw2" id="db-on" role="switch" aria-label="대시보드 서버 켜기"></button></div>
        <div style="display:flex;gap:6px"><button class="btn pri" data-open="/map.html" title="지금 수집 중인 경남 강수 지도(500m 격자 · 관측소 · 특보)">실황 열기</button><button class="btn" data-open="DEMO" title="굳혀 둔 호우 상황(가상)으로 지도(:8001) — 실황 서버와 함께 뜹니다">데모 열기</button></div>
        <div class="hint" id="db-hint"></div>
        <div id="db-ask" hidden class="card2" style="border-color:var(--warn)"></div></div>
      <div class="card2"><h3>자료를 어디서 받을까요</h3>
        <div class="hint" style="margin-bottom:2px">기상 자료</div>
        <div class="seg" style="display:grid" id="db-kma">
          <span data-v="kma" tabindex="0">기상청 API — 이 PC 가 직접<br><small class="hint">이 PC 의 기상청 키로 부릅니다.</small></span>
          <span data-v="server" tabindex="0">기상 서버 — 서버가 받아 둔 것<br><small class="hint">기상청 호출을 아낍니다(서버 읽기 열쇠 GN_SERVER_KEY · 읽기만, 이 PC 에서 서버로 보내는 것은 없습니다).</small></span></div>
        <div class="hint" style="margin:8px 0 2px${BJ ? "" : ";display:none"}">스방(경남 AWS · 내부망)</div>
        <div class="seg" id="db-bj"${BJ ? "" : " style=\"display:none\""}><span data-v="1" tabindex="0">쓴다 — 이 PC 가 수집</span><span data-v="0" tabindex="0">안 쓴다</span></div>
        <div class="msg" id="db-combo" style="margin-top:8px"></div>
        <div style="display:flex;gap:6px;align-items:center"><label class="hint">기상 서버 주소</label><input class="in2" id="db-url" style="flex:1" value="${E(D.server)}" aria-label="서버 주소"><button class="btn" id="db-chk">연결 확인</button></div>
        <div class="msg" id="db-chkm"></div>
        <div class="hint">폴더 위치(자체 호스팅)는 설정 → 연결 프로그램.</div></div></div>`;
    const 조합 = { "kma1": ["기상청 API + 스방(내부망)", "이 PC 에 대시보드를 띄웁니다 — 기상청도 스방도 이 PC 가 받습니다."],
                   "kma0": ["기상청 API만", "이 PC 에 대시보드를 띄웁니다 — 기상청만 이 PC 가 받고, 경남 AWS(스방)는 뺍니다."],
                   "server1": ["기상 서버 + 스방(내부망)", "이 PC 에 대시보드를 띄웁니다 — 기상청 자료는 서버에서 읽고, 스방만 이 PC 가 수집합니다(행망 PC)."],
                   "server0": ["기상 서버만(언레이드)", "이 PC 에는 아무것도 띄우지 않고 서버 화면을 엽니다 — 스방(경남 AWS)은 없습니다."] };
    const drawMode = () => {
      q("#db-kma").querySelectorAll("[data-v]").forEach(x => x.classList.toggle("on", x.dataset.v === kma));
      q("#db-bj").querySelectorAll("[data-v]").forEach(x => x.classList.toggle("on", (x.dataset.v === "1") === !!bj));
      const [n, d] = 조합[kma + (bj ? 1 : 0)];
      q("#db-combo").innerHTML = `<b>${E(n)}</b> — ${E(d)}`;
    };
    function draw() {
      q("#db-dot").style.background = DOT[st.dot] || DOT.none;
      const t = q("#db-txt"); t.textContent = st.text; t.style.color = st.fg && st.fg !== "gray" ? st.fg : "";
      q("#db-msg").textContent = st.msg || "";
      const sw = q("#db-on"); sw.hidden = !!st.server; sw.setAttribute("aria-checked", !!st.on);
      q("#db-hint").textContent = st.server ? `서버 모드 — [열기]가 ${st.server} 를 엽니다` : "켜면 서버만 창 없이 띄웁니다 — 이미 떠 있으면 거기에 붙습니다. 끄거나 새 런처를 닫으면 이 런처가 띄운 서버만 내립니다.";
      const a = q("#db-ask");
      a.hidden = !st.ask;
      if (st.ask) a.innerHTML = `<div class="hint">설정된 대시보드 폴더를 못 찾았습니다(${E(st.ask.why)}).<br>${E(st.ask.path)}<br><br>이 폴더를 쓸까요?<br><b>${E(st.ask.found)}</b><br>(설정 → 연결 프로그램에 저장됩니다)</div><div style="display:flex;gap:6px"><button class="btn pri" id="db-use">이 폴더 쓰기</button><button class="btn" id="db-no">아니요</button></div>`;
    }
    el.addEventListener("click", async e => {
      const t = e.target;
      const m = t.closest("#db-kma [data-v]"); if (m) { kma = m.dataset.v; drawMode(); return; }
      const b = t.closest("#db-bj [data-v]"); if (b) { bj = b.dataset.v === "1"; drawMode(); return; }
      const o = t.closest("[data-open]"); if (o) { st = await call("열기", o.dataset.open); draw(); return; }
      if (t.closest("#db-on")) { try { st = await call(st.on ? "끄기" : "켜기"); } catch (x) { toast(E(x.message)); } draw(); return; }
      if (t.closest("#db-use")) { st = await call("폴더쓰기", st.ask.found); draw(); return; }
      if (t.closest("#db-no")) { q("#db-ask").hidden = true; return; }
      if (t.closest("#db-chk")) {
        const msg = q("#db-chkm"); msg.textContent = "확인 중…"; msg.className = "msg";
        const ok = await call("연결확인", q("#db-url").value).catch(() => false);
        msg.textContent = ok ? "됨 — 대시보드가 답합니다" : "안 됨 — 주소 · Tailscale · 서버를 확인하세요"; msg.className = "msg " + (ok ? "ok" : "bad");
      }
    });
    drawMode(); draw();
    call("확인하기").then(s => { st = s; draw(); }).catch(() => {});
    const poll = setInterval(async () => { if (!el.isConnected) { if (el.dataset.seen) clearInterval(poll); return; } el.dataset.seen = 1; try { st = await call("상태"); draw(); } catch {} }, 1500);
    return { save: async () => { st = await call("저장", kma, bj, q("#db-url").value); draw(); toast("<b>✓</b> 대시보드 설정을 저장했습니다"); } };
  },
};
