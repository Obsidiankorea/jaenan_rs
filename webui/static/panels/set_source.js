"use strict";
/* 설정 › 자료 받는 곳 — 기상청 자료를 우리 지도 서버(gisang.day, GN_URL · GN_API_KEY)에서 받을지 기상청에 직접 받을지.
   PC 앱(app/src/panels.rs set_source)과 보고서 서버 화면(/ui/source.html — /api/data-source)이 같이 쓴다.
   call("읽기") → {mode, modes:[{v,label}], gn_url, gn_url_default, gn_key, kma_key_set, status, editable, parallel:{value, effective, from, mem_cap, max}}
   call("저장", {mode, gn_url, gn_key, parallel}) → 글  (동시에 만들기 — 1 = 하나씩) · call("확인", {gn_url, gn_key}) → {server:{ok,msg}, kma:{ok,msg}} */
PANELS.set_source = {
  title: "자료 받는 곳", group: "설정", order: 25,
  async render(el, call) {
    const K = window.KIT, d = await call("읽기");
    const via = d.status?.via_server;   // 당분간 서버 경유 안내 글(아니면 없음) — 고르기는 보이기만 한다
    const tip = {
      auto: "지도 서버에서 먼저 받고, 서버가 안 되거나 그 자료가 서버에 없으면 기상청에 직접(2분 동안) 받습니다. 보통은 이것.",
      server: "지도 서버에서만 받습니다. 기상청에는 직접 묻지 않아요 — 서버에 없는 자료는 이름을 대며 실패합니다.",
      kma: "기상청에 직접만 받습니다(이 쪽 기상청 키). 지도 서버는 부르지 않습니다.",
    };
    const st = d.status || {}, sv = st.server || {}, last = st.last;
    const state = { ok: ["정상", true], down: [via ? "안 됨" : `안 됨 — ${sv.down_left ?? "?"}초 동안 기상청 직접`, false], dead: ["멈춤", false], error: ["마지막에 실패", false], off: ["주소 · 열쇠 없음", undefined], unknown: ["아직 안 불러 봄", undefined] }[sv.state] || ["—", undefined];
    const ago = s => s == null ? "" : s < 60 ? `${s}초 전` : s < 3600 ? `${Math.round(s / 60)}분 전` : `${Math.round(s / 3600)}시간 전`;
    const ro = d.editable === false;
    el.innerHTML = K.card("자료 받는 곳", "기상청 자료를 어디서", `
        ${K.via(st.direct?.note, `서버가 돌아오면 저절로 되돌아갑니다(2분마다 다시 물어봅니다).`)}
        ${K.via(via, "아래 고르기는 그대로 두었다가 풀리면 다시 씁니다.")}
        <div class="row2"><span style="width:110px">받는 곳</span><div class="seg ${via ? "off" : ""}" id="s-mode" role="radiogroup" aria-label="자료 받는 곳" ${via ? 'aria-disabled="true"' : ""}>${(d.modes || []).map(m => `<span role="radio" tabindex="0" data-v="${esc(m.v)}" class="${d.mode === m.v ? "on" : ""}" aria-checked="${d.mode === m.v}">${esc(m.label)}</span>`).join("")}</div></div>
        <div class="hint" id="s-tip" ${via ? "hidden" : ""}>${esc(tip[d.mode] || "")}</div>
        ${st.from === "env" ? `<div class="msg bad">서버 환경변수 GN_DATA_SOURCE 가 정해 두었습니다 — 여기서 바꿔도 다시 켤 때까지 그 값이 이깁니다</div>` : ""}`)
      + K.card("지도 서버", "우리 서버(대시보드)", `
        <div class="fld" style="grid-template-columns:110px 1fr"><label for="s-url">서버 주소</label>
          <input class="in2" id="s-url" value="${esc(d.gn_url || "")}" placeholder="${esc(d.gn_url_default || "")}" spellcheck="false" ${ro ? "readonly" : ""}></div>
        <div class="fld" style="grid-template-columns:110px 1fr auto"><label for="s-key">기계 열쇠</label>
          ${ro ? `<span>${d.key_set ? "있음(서버 api_keys.txt)" : "없음"}</span><span></span>`
               : `<input class="in2" type="password" id="s-key" value="${esc(d.gn_key || "")}" autocomplete="off" spellcheck="false" aria-label="GN_API_KEY"><button class="btn" id="s-show">보기</button>`}</div>
        <div class="hint">api_keys.txt 의 GN_URL · GN_API_KEY(X-GN-Key 로 보냅니다). ${ro ? "서버는 api_keys.txt 를 읽기만 합니다 — 주소 · 열쇠는 NAS 에서 고치세요." : "비우면 [API 키]의 gisang.day 서버 읽기 열쇠(GN_SERVER_KEY)로 받습니다(그것도 없으면 기상 서버 토큰으로)."}
          기상청 키(ORG_API_KEY): ${d.kma_key_set ? "있음" : "<b>없음</b> — [API 키]에서"}</div>`)
      + (d.parallel ? K.card("동시에 만들기", "보고서를 몇 개까지 같이", `
        <div class="row2"><span style="width:110px">동시에</span><div class="seg" id="s-par" role="radiogroup" aria-label="동시에 만들기">${Array.from({ length: d.parallel.max || 6 }, (_, i) => i + 1).map(n => `<span role="radio" tabindex="0" data-v="${n}" class="${d.parallel.value === n ? "on" : ""}" aria-checked="${d.parallel.value === n}">${n === 1 ? "1 (하나씩)" : n}</span>`).join("")}</div></div>
        <div class="hint">여러 보고서를 눌러 두면 이만큼 같이 만들고 나머지는 차례를 기다립니다(진행 칸에 '대기'). 같은 자료는 한 번만 받아 나눠 씁니다.
          ${d.parallel.effective < d.parallel.value ? `<b>지금은 ${d.parallel.effective}개</b> — 메모리 한도(보고서 하나 약 800MB)로 막혔습니다. ` : ""}${d.parallel.from === "env" ? "환경변수 GN_REPORT_PARALLEL 이 정해 두었습니다 — 바꿔도 그 값이 이깁니다." : ""}</div>`) : "")
      + K.card("지금 상태", "", `
        <div class="row2"><span style="width:110px">지도 서버</span><span class="msg" id="s-state"></span></div>
        <div class="row2"><span style="width:110px">마지막으로</span><span class="msg">${last ? `${esc(last.label)} — ${esc(last.item)} ${last.ok ? "받음" : "실패"} (${ago(last.ago)})` : "아직 받은 자료 없음"}</span></div>
        <div class="row2"><span style="width:110px">받은 수</span><span class="msg">지도 서버 ${sv.ok ?? 0}번(실패 ${sv.fail ?? 0}) · 기상청 직접 ${st.kma?.ok ?? 0}번(실패 ${st.kma?.fail ?? 0})</span></div>
        ${sv.last_error ? `<div class="hint">서버 마지막 실패: ${esc(sv.last_error.why)} (${ago(sv.last_error.ago)})</div>` : ""}
        <div class="row2"><button class="btn" id="s-test">연결 확인</button><span class="msg" id="s-test-m"></span></div>
        <div class="msg" id="s-test-k"></div>`)
      + `<div class="row2"><span class="msg" id="s-msg"></span><span style="flex:1"></span><button class="btn pri" id="s-save">저장</button></div>`;
    const q = s => el.querySelector(s);
    K.msg(q("#s-state"), state[1], state[0] + (sv.last_ok_ago != null ? ` · 마지막 성공 ${ago(sv.last_ok_ago)}` : ""));
    el.addEventListener("click", e => {
      const pp = e.target.closest("#s-par span");
      if (pp) pp.parentElement.querySelectorAll("span").forEach(x => { x.classList.toggle("on", x === pp); x.setAttribute("aria-checked", x === pp); });
      const s = e.target.closest("#s-mode span");
      if (s && !via) {
        s.parentElement.querySelectorAll("span").forEach(x => { x.classList.toggle("on", x === s); x.setAttribute("aria-checked", x === s); });
        q("#s-tip").textContent = tip[s.dataset.v] || "";
      }
    });
    el.addEventListener("keydown", e => {
      const s = e.target.closest("#s-mode span, #s-par span");
      if (s && (e.key === "Enter" || e.key === " ")) { e.preventDefault(); s.click(); }
    });
    if (q("#s-show")) q("#s-show").onclick = () => { const i = q("#s-key"); i.type = i.type === "password" ? "text" : "password"; q("#s-show").textContent = i.type === "password" ? "보기" : "가리기"; };
    const vals = () => ({ mode: q("#s-mode .on")?.dataset.v || "auto", ...(q("#s-par .on") ? { parallel: +q("#s-par .on").dataset.v } : {}), ...(ro ? {} : { gn_url: q("#s-url").value.trim(), gn_key: q("#s-key").value.trim() }) });
    q("#s-test").onclick = () => K.busy(q("#s-test"), async () => {
      K.msg(q("#s-test-m"), null, via ? "서버를 확인하는 중…" : "두 갈래를 확인하는 중…"); q("#s-test-k").textContent = "";
      try {
        const r = await call("확인", vals());
        K.msg(q("#s-test-m"), r.server.ok, `지도 서버: ${r.server.msg}`);
        K.msg(q("#s-test-k"), r.kma.ok ?? undefined, `기상청 직접: ${r.kma.msg}`);
      } catch (e) { K.msg(q("#s-test-m"), false, e.message); }
    });
    q("#s-save").onclick = () => K.busy(q("#s-save"), async () => {
      try { K.msg(q("#s-msg"), true, await call("저장", vals())); } catch (e) { K.msg(q("#s-msg"), false, e.message.replace(/^\w+: /, "")); }
    });
  },
};
