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
        <div style="display:flex;gap:6px"><button class="btn pri" data-open="/map.html" title="지금 수집 중인 경남 강수 지도(500m 격자 · 관측소 · 특보)">실황 열기</button><button class="btn" data-open="DEMO" title="굳혀 둔 호우 상황(가상)으로 지도(:8001) — 실황 서버와 함께 뜹니다">데모 열기</button>
          <span style="flex:1"></span><button class="btn pri" id="db-launch" title="대시보드 프로그램을 이 PC 에서 띄워 앱 창(주소창 없이)으로 엽니다 — 자료는 오른쪽 '자료를 어디서 받을까요' 대로">런처 열기</button><button class="btn" id="db-lstop" hidden>런처 끄기</button></div>
        <div class="hint" id="db-hint"></div>
        <div class="msg" id="db-local"></div>
        <div id="db-ask" hidden class="card2" style="border-color:var(--warn)"></div></div>
      <div class="card2"><h3>자료를 어디서 받을까요</h3>
        ${window.KIT.via(D.via, "고른 것은 그대로 두었다가 풀리면 다시 씁니다.")}
        <div class="hint" style="margin-bottom:2px">기상 자료</div>
        <div class="seg ${D.via ? "off" : ""}" style="display:grid" id="db-kma">
          <span data-v="kma" tabindex="0">기상청 API — 이 PC 가 직접<br><small class="hint">이 PC 의 기상청 키로 부릅니다.</small></span>
          <span data-v="server" tabindex="0">기상 서버 — 서버가 받아 둔 것<br><small class="hint">기상청 호출을 아낍니다(서버 읽기 열쇠 GN_SERVER_KEY · 읽기만, 이 PC 에서 서버로 보내는 것은 없습니다).</small></span></div>
        <div class="seg" id="db-bj" style="display:none"><span data-v="1" tabindex="0">쓴다 — 이 PC 가 수집</span><span data-v="0" tabindex="0">안 쓴다</span></div>
        <div class="msg" id="db-combo" style="margin-top:8px"></div>
        <div class="hint" style="margin:4px 0 8px">스방(경남 AWS 212곳 · 내부망) — 행망 PC 에서 [런처 열기]를 누르면 위에서 무엇을 골랐든 스방은 이 PC 가 따로 모아 같이 보여 줍니다(계정: API 키의 BANGJAE_ID · BANGJAE_PW 또는 스방 프로그램 계정). 행망 밖이면 스방 없이 뜹니다.</div>
        <div style="display:flex;gap:6px;align-items:center"><label class="hint">기상 서버 주소</label><input class="in2" id="db-url" style="flex:1" value="${E(D.server)}" aria-label="서버 주소"><button class="btn" id="db-chk">연결 확인</button></div>
        <div class="msg" id="db-chkm"></div>
        <div class="hint">폴더 위치(자체 호스팅)는 설정 → 연결 프로그램.</div></div>
      <div class="card2"><h3>자동</h3>
        <label class="row2" style="cursor:pointer"><input type="checkbox" id="db-auto" ${D.auto === true ? "checked" : ""}><div class="lab"><b>앱을 켤 때 대시보드(지도)도 띄우기</b><small>기본 꺼짐 — 켜면 앱을 켤 때마다(업데이트 뒤 다시 켜질 때도) 지도를 같이 엽니다. 한 번이라도 [런처 열기]를 한 PC 에서</small></div></label>
        <label class="row2" style="cursor:pointer"><input type="checkbox" id="db-fb" ${D.fallback !== false ? "checked" : ""}><div class="lab"><b>gisang.day 가 안 되면 기상청 API 로</b><small>${D.via ? "당분간은 나스가 멈춘 채 10분 이어질 때만(자료가 늦은 것으로는 바꾸지 않습니다)" : "서버가 3분 연이어 답하지 않거나 자료가 30분 넘게 멎으면"} 이 PC 가 직접 받는 모드로 바꿔 다시 띄우고, 서버가 5분 연이어 되면 되돌립니다(기상청 키 ORG_API_KEY 가 있어야)</small></div></label></div>
      <div class="card2"><h3>이 PC 자료 <small>[런처 열기]가 모은 것</small></h3>
        <div class="row2"><div class="lab"><b id="db-size">읽는 중…</b><small id="db-path" style="word-break:break-all;user-select:text"></small></div></div>
        <div style="display:flex;gap:6px"><button class="btn" id="db-dir">폴더 열기</button><button class="btn" id="db-clear">자료 비우기</button></div>
        <div class="msg" id="db-clm"></div>
        <div class="hint">비우면 스방 · 기상청에서 받아 쌓은 강수 · 예보 · 격자만 지웁니다. 지도 설정 · 게시물 · 근무자 · 판단 기록과 보고서 앱 설정은 남습니다.</div></div></div>`;
    /* [런처 열기]가 쓰는 받는 곳(스방 말고 나머지 자료). 스방은 고르지 않는다 — 행망 PC 면 늘 이 PC 가 모은다(dashlocal.rs) */
    const 조합 = { kma: ["자체 API — 이 PC 가 기상청에서", "[런처 열기]가 이 PC 에 대시보드를 띄우고 이 PC 의 기상청 키(ORG_API_KEY)로 직접 모읍니다. 처음 몇 분은 지도가 비어 있다가 채워집니다."],
                   server: ["gisang.day 에서 받기", "[런처 열기]가 이 PC 에 대시보드를 띄우고 gisang.day 가 받아 둔 자료를 서버 읽기 열쇠(GN_SERVER_KEY)로 보여 줍니다 — 기상청 호출 없음 · 보기만. [실황 열기]는 서버 화면을 바로 엽니다."] };
    const kmaOf = () => kma === "kma" ? "kma" : "server";
    const drawMode = () => {
      q("#db-kma").querySelectorAll("[data-v]").forEach(x => x.classList.toggle("on", x.dataset.v === kmaOf()));
      const [n, d] = 조합[kmaOf()];
      q("#db-combo").innerHTML = `<b>${E(n)}</b> — ${E(d)}`;
    };
    const mb = n => n >= 1073741824 ? `${(n / 1073741824).toFixed(1)}GB` : n >= 1048576 ? `${(n / 1048576).toFixed(0)}MB` : `${Math.ceil(n / 1024)}KB`;
    const drawStore = async () => {
      try {
        const s = await call("자료위치");
        q("#db-size").textContent = s.exists ? `${mb(s.total_bytes)} (DB ${mb(s.db_bytes)})` : "아직 모은 자료가 없습니다";
        q("#db-path").textContent = s.db;
        q("#db-dir").disabled = q("#db-clear").disabled = !s.exists;
      } catch (x) { q("#db-size").textContent = "자료 위치를 못 읽었습니다"; q("#db-path").textContent = x.message || String(x); }
    };
    function draw() {
      q("#db-dot").style.background = DOT[st.dot] || DOT.none;
      const t = q("#db-txt"); t.textContent = st.text; t.style.color = st.fg && st.fg !== "gray" ? st.fg : "";
      q("#db-msg").textContent = st.msg || "";
      const sw = q("#db-on"); sw.hidden = !!st.server; sw.setAttribute("aria-checked", !!st.on);
      q("#db-hint").textContent = st.server ? `서버 모드 — [열기]가 ${st.server} 를 엽니다` : "켜면 서버만 창 없이 띄웁니다 — 이미 떠 있으면 거기에 붙습니다. 끄거나 새 런처를 닫으면 이 런처가 띄운 서버만 내립니다.";
      const L = st.local || {}, lm = q("#db-local");
      q("#db-lstop").hidden = !L.on;
      if (!q("#db-launch").disabled) {
        lm.className = "msg" + (L.on ? " ok" : "");
        lm.innerHTML = L.busy ? E(L.busy) : L.on ? `이 PC 대시보드 켜짐 — ${L.mode === "kma" ? "자체 API" : "gisang.day 에서 받기"}${L.bangjae ? " + 스방(이 PC 수집)" : " · 스방 없음(행망 밖)"} · <a href="#" data-lurl="${E(L.url)}">${E(L.url)}</a>${L.version ? ` · 판 ${E(L.version)}` : ""}`
          : L.os ? `런처 — 처음 누르면 이 PC 용 대시보드(${E(L.os)})를 내려받습니다${L.version ? `(받아 둔 판 ${E(L.version)})` : ""}. 앱을 닫으면 같이 꺼집니다.` : "이 운영체제용 대시보드는 없습니다(윈도 64비트 · M 시리즈 맥만).";
        if (L.why && !L.busy) lm.innerHTML += `<br><span style="color:var(--warn)">${E(L.why)}</span>`;  // 띄우지 못한 까닭(서버에서 받기로 되돌렸을 때도)
      } else if (L.busy) lm.textContent = L.busy;
      const a = q("#db-ask");
      a.hidden = !st.ask;
      if (st.ask) a.innerHTML = `<div class="hint">설정된 대시보드 폴더를 못 찾았습니다(${E(st.ask.why)}).<br>${E(st.ask.path)}<br><br>이 폴더를 쓸까요?<br><b>${E(st.ask.found)}</b><br>(설정 → 연결 프로그램에 저장됩니다)</div><div style="display:flex;gap:6px"><button class="btn pri" id="db-use">이 폴더 쓰기</button><button class="btn" id="db-no">아니요</button></div>`;
    }
    el.addEventListener("click", async e => {
      const t = e.target;
      const m = t.closest("#db-kma [data-v]"); if (m) { if (!D.via) { kma = m.dataset.v; drawMode(); } return; }
      const b = t.closest("#db-bj [data-v]"); if (b) { bj = b.dataset.v === "1"; drawMode(); return; }
      const o = t.closest("[data-open]"); if (o) { st = await call("열기", o.dataset.open); draw(); return; }
      const lb = t.closest("#db-launch");
      if (lb) {
        lb.disabled = true; const lm = q("#db-local"); lm.className = "msg"; lm.textContent = "띄우는 중… (처음은 내려받느라 1~2분)";
        try { st = await call("런처열기", kmaOf()); toast("<b>✓</b> 이 PC 대시보드를 열었습니다"); lb.disabled = false; draw(); }
        catch (x) { lb.disabled = false; lm.className = "msg bad"; lm.textContent = x.message || String(x); }
        return;
      }
      if (t.closest("#db-dir")) { try { await call("자료폴더"); } catch (x) { toast(E(x.message || String(x))); } return; }
      const cb = t.closest("#db-clear");
      if (cb) {
        const on = !!st.local?.on;
        if (await askBox("이 PC 자료 비우기", `이 PC 가 받아 쌓은 강수 · 예보 · 격자를 지웁니다. 되돌릴 수 없습니다. 스방은 최근 8일치만 저절로 다시 받습니다.${on ? " 켜져 있는 대시보드는 껐다가 다시 띄웁니다." : ""}`, [["no", "취소", 1], ["yes", "비우기"]]) !== "yes") return;
        const cm = q("#db-clm"), lb2 = q("#db-launch");
        cb.disabled = lb2.disabled = true; cm.className = "msg"; cm.textContent = "비우는 중… (자료가 많으면 몇 분)";
        try { st = await call("자료비우기"); cm.className = "msg ok"; cm.textContent = "비웠습니다"; }
        catch (x) { cm.className = "msg bad"; cm.textContent = x.message || String(x); }
        lb2.disabled = false; draw(); await drawStore(); return;
      }
      if (t.closest("#db-lstop")) { st = await call("런처끄기"); draw(); return; }
      const lu = t.closest("[data-lurl]"); if (lu) { e.preventDefault(); API.open_url(lu.dataset.lurl); return; }
      if (t.closest("#db-on")) { try { st = await call(st.on ? "끄기" : "켜기"); } catch (x) { toast(E(x.message)); } draw(); return; }
      if (t.closest("#db-use")) { st = await call("폴더쓰기", st.ask.found); draw(); return; }
      if (t.closest("#db-no")) { q("#db-ask").hidden = true; return; }
      if (t.closest("#db-chk")) {
        const msg = q("#db-chkm"); msg.textContent = "확인 중…"; msg.className = "msg";
        const ok = await call("연결확인", q("#db-url").value).catch(() => false);
        msg.textContent = ok ? "됨 — 대시보드가 답합니다" : "안 됨 — 주소 · Tailscale · 서버를 확인하세요"; msg.className = "msg " + (ok ? "ok" : "bad");
      }
    });
    drawMode(); draw(); drawStore();
    call("확인하기").then(s => { st = s; draw(); }).catch(() => {});
    const poll = setInterval(async () => { if (!el.isConnected) { if (el.dataset.seen) clearInterval(poll); return; } el.dataset.seen = 1; try { st = await call("상태"); draw(); } catch {} }, 1500);
    return { save: async () => { st = await call("저장", kmaOf(), false, q("#db-url").value, q("#db-auto").checked, q("#db-fb").checked); draw(); toast("<b>✓</b> 대시보드 설정을 저장했습니다"); } };
  },
};
