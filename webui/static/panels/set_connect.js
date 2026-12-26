"use strict";
/* 설정 › 연결 프로그램 — 대시보드 · 스방 강우 · 기상 서버(동기화 · 기상청 길) · 서버 명령어(텔레그램 봇) · 도움말.
   옛 전체설정 [연결 프로그램] + bot_settings 창. 파이썬 set_connect.py */
PANELS.set_connect = {
  title: "연결 프로그램", group: "설정", order: 30,
  async render(el, call) {
    const K = window.KIT, d = await call("읽기");
    const path = (id, v, auto) => `<div class="row2"><input class="in2" id="${id}" value="${esc(v)}" style="flex:1" spellcheck="false" aria-label="폴더">
      <button class="btn" data-pick="${id}">찾기</button>${auto ? `<button class="btn" data-auto="${id}">자동</button>` : ""}</div><span class="msg" id="${id}-m"></span>`;
    el.innerHTML = `<div class="hint">이 프로그램은 여러 파이썬 프로그램을 잇는 판입니다. 아래는 안에서 빌려 쓰는 별도 프로그램의 위치예요.
        상대경로는 이 프로그램 폴더 기준 — 폴더들을 같은 부모 아래 나란히 두면 PC 가 바뀌어도 그대로 됩니다.</div>`
      + K.card("대시보드", "run.bat 이 있는 곳", `<div class="hint">런처의 [대시보드 ▶ 열기]가 이 폴더의 run.bat 을 띄웁니다(떠 있으면 창만). 두 폴더를 나란히 두면 ..\\monitoring 그대로.</div>` + path("c-dash", d.dash, true))
      + (!BJ ? "" : K.card("스방 강우 (bangjae)", "app.py 가 있는 곳", `<div class="hint">카톡보고 [스방 강우] 창 · 일일상황보고 [06시(평균)] · 긴급보고서 스방 다우지점이 이 폴더의 bangjae 를 빌려 씁니다(경남 스마트 통합 방재시스템, 내부망).</div>` + path("c-bj", d.bj, true)))
      + K.card("기상 서버 (언레이드)", "", `<div class="hint">언레이드의 기상 그림 API(움짤 · 종합 · 실측 · 예측 · 특보지도)가 이 PC 와 같은 그림 설정을 쓰게 보냅니다.
          설정은 이 PC 에서만 고치고 서버는 받아 씁니다. 토큰은 [API 키]의 '기상 서버 토큰'(저장한 값).</div>
        <div class="row2"><span style="width:110px">서버 주소</span><input class="in2" id="c-srv" value="${esc(d.srv)}" style="flex:1" spellcheck="false" aria-label="서버 주소"><button class="btn" id="c-chk">연결 확인</button></div>
        <div class="row2"><span style="width:110px">데이터 받는 곳</span><div class="seg ${d.via ? "off" : ""}" id="c-route" role="radiogroup" ${d.via ? 'aria-disabled="true"' : ""}>${[["server", "서버"], ["kma", "API 직접"]].map(([v, t]) => `<span role="radio" tabindex="0" data-v="${v}" class="${d.route === v ? "on" : ""}" aria-checked="${d.route === v}">${t}</span>`).join("")}</div></div>
        ${K.via(d.via, "위 고르기는 그대로 두었다가 풀리면 다시 씁니다.")}
        <div class="hint">기상청 자료 · 하천 수위(홍수통제소)를 어디서 받을지. 서버 = 위 서버가 제 키로 대신 받아 준다([API 키]의 서버 토큰 필요) — 서버가 안 되면 이 PC 키로 직접 · API 직접 = 이 PC 키로 기상청 · 홍수통제소에 바로 — 못 닿으면(내부망) 서버로. 하천 수위를 직접 받으려면 [API 키]에 홍수통제소 키(HRFCO_KEY). 스방은 늘 이 PC 에서 직접.</div>
        <div class="row2"><div class="lab"><b>긴급보고서 설정 · 특보 옵션을 저장하면 서버에도 보내기</b></div>${K.sw(d.sync, 'id="c-sync"', "저장하면 서버에도 보내기")}</div>
        <div class="row2" style="flex-wrap:wrap"><button class="btn" id="c-push">지금 보내기</button><button class="btn" id="c-pull">서버 설정 받기</button><span style="width:10px"></span>
          <button class="btn" id="c-bot">서버 명령어 설정</button><button class="btn" id="c-help">도움말</button></div>
        <span class="msg" id="c-srv-m"></span><div id="c-bot-box" hidden></div><div id="c-help-box" hidden></div>`)
      + K.card("위키", "어디서 읽나", `<div class="row2"><span style="width:110px">위키 출처</span><div class="seg" id="c-wsrc" role="radiogroup">${[["server", "서버에서 받기"], ["folder", "이 PC 폴더"]].map(([v, t]) => `<span role="radio" tabindex="0" data-v="${v}" class="${d.wiki_src === v ? "on" : ""}" aria-checked="${d.wiki_src === v}">${t}</span>`).join("")}</div></div>
        <div class="hint">서버에서 받기 = 기상 서버에 올라간 판을 받아 이 PC 에 사본으로 둡니다. ${d.wiki_local ? `지금 사본: ${esc(d.wiki_local.at || "")} 판 · 글 ${d.wiki_local.files ?? "?"}개${d.wiki_local.from === "seed" ? "(설치본에 든 사본)" : ""}.` : "아직 받은 사본이 없습니다."}<br>이 PC 폴더 = 아래 폴더를 그대로 읽습니다. GitHub 에서 jaenan-wiki 를 받은(git clone) 폴더면 켤 때 · 5분마다 새 글을 스스로 받습니다.</div>
        <div class="row2"><span style="width:110px">위키 폴더</span><div style="flex:1">${path("c-wiki", d.wiki_dir, false)}</div></div>`)
      + K.card("보고서 엔진", "서버판 보고서를 이 PC 에서 만들 때", `<div class="row2"><span style="width:110px">엔진</span><div class="seg" id="c-engine" role="radiogroup">${[["pyhwpx", "pyhwpx (이 PC 한글)"], ["rhwp", "rhwp (한글 없이)"]].map(([v, t]) => `<span role="radio" tabindex="0" data-v="${v}" class="${d.engine === v ? "on" : ""}" aria-checked="${d.engine === v}">${t}</span>`).join("")}</div></div>
        <div class="hint">pyhwpx = 이 PC 의 한글이 직접 조판(모양이 가장 정확, 한글이 깔려 있어야) · rhwp = 한글 없이 만든다(서버와 같은 엔진, 빠름). rhwp: ${esc(d.rhwp[1])}${d.rhwp[0] ? "" : " — 고르면 한글로 물러섭니다"}.
          새 런처의 서버판 보고서(상황판단회의 · 기상전망 · 기후재난 · 태풍 · 강우예상 …), rhwp 면 기상상황 · 일일상황 · 호우 대처상황 보고(⚙ 옵션 그대로 — 06시 입력 · 17시 대기는 한글)도, 그리고 대시보드가 이 PC 에 부탁하는 보고서에 씁니다. 메인 화면 왼쪽 아래 '보고서 엔진'을 눌러도 바뀝니다.</div>
        <div class="row2"><div class="lab"><b>대시보드 보고서를 이 PC 엔진으로</b><small>런처로 대시보드를 켜면 이 PC 에 보고서 서버(127.0.0.1)를 같이 띄워, 대시보드 보고서 창이 내부망 자료(스방)로 만든다</small></div>${K.sw(d.local_report, 'id="c-local"', "대시보드 보고서를 이 PC 엔진으로")}</div>`)
      + `<div class="row2"><span class="msg" id="c-msg"></span><span style="flex:1"></span><button class="btn pri" id="c-save">저장</button></div>`;
    K.bind(el);
    const q = s => el.querySelector(s);
    if (d.last) K.msg(q("#c-srv-m"), d.last[0], d.last[1]);
    // 경로 — 고칠 때마다 풀어서 어디를 가리키나 · 맞나
    const chk = { "c-dash": "대시보드확인", "c-bj": "스방확인", "c-wiki": "위키확인" }, auto = { "c-dash": "대시보드자동", "c-bj": "스방자동" };
    const look = async id => {
      try { const r = await call(chk[id], q("#" + id).value); K.msg(q(`#${id}-m`), r.ok, `→ ${r.path}   ${r.why}${r.warn ? `\n⚠ ${r.warn}` : ""}`); q(`#${id}-m`).style.whiteSpace = "pre-line"; }
      catch (e) { K.msg(q(`#${id}-m`), false, e.message); }
    };
    for (const id of Object.keys(chk).filter(id => q("#" + id))) { q("#" + id).addEventListener("input", () => look(id)); look(id); }
    el.addEventListener("click", async e => {
      const p = e.target.closest("[data-pick]");
      if (p) {
        const id = p.dataset.pick, start = await call("찾기시작", q("#" + id).value);
        const f = await API.pick_folder(start);
        if (f && id === "c-wiki") {   // 위키는 절대 경로 그대로 — 고르면 출처도 '이 PC 폴더'로
          q("#" + id).value = f; look(id);
          q("#c-wsrc").querySelectorAll("span").forEach(x => { x.classList.toggle("on", x.dataset.v === "folder"); x.setAttribute("aria-checked", x.dataset.v === "folder"); });
          return;
        }
        if (f) { q("#" + id).value = await call("상대로", f); look(id); }
        return;
      }
      const a = e.target.closest("[data-auto]");
      if (a) {
        const id = a.dataset.auto, v = await call(auto[id]);
        if (v) { q("#" + id).value = v; look(id); }
        else K.msg(q(`#${id}-m`), false, "이 프로그램 폴더 옆에서 못 찾았습니다 — [찾기]로 고르세요");
        return;
      }
      const s = e.target.closest("#c-route span, #c-engine span, #c-wsrc span");
      if (s && !s.closest(".off")) s.parentElement.querySelectorAll("span").forEach(x => { x.classList.toggle("on", x === s); x.setAttribute("aria-checked", x === s); });
    });
    const url = () => q("#c-srv").value.trim();
    const srv = (btn, fn, wait) => K.busy(btn, async () => {
      K.msg(q("#c-srv-m"), null, wait);
      try { const [ok, t] = await call(fn, url()); K.msg(q("#c-srv-m"), ok, t); } catch (e) { K.msg(q("#c-srv-m"), false, e.message); }
    });
    q("#c-chk").onclick = () => srv(q("#c-chk"), "서버확인", "확인 중…");
    q("#c-push").onclick = () => srv(q("#c-push"), "서버보내기", "보내는 중… (저장된 설정을 보냅니다)");
    q("#c-pull").onclick = () => {
      if (!K.ask("서버의 그림 설정으로 이 PC 의 긴급보고서 설정 · 특보 옵션을 덮어쓸까요?\n(보통은 이 PC 에서 고쳐 보내므로 필요 없습니다)")) return;
      srv(q("#c-pull"), "서버받기", "받는 중…");
    };
    q("#c-save").onclick = () => K.busy(q("#c-save"), async () => {
      const route = q("#c-route .on")?.dataset.v || "server";
      const engine = q("#c-engine .on")?.dataset.v || "pyhwpx";
      try { await call("저장", { dash: q("#c-dash").value, bj: q("#c-bj").value, srv: url(), sync: K.on(q("#c-sync")), route, engine, local_report: K.on(q("#c-local")), wiki_src: q("#c-wsrc .on")?.dataset.v, wiki_dir: q("#c-wiki")?.value }); K.msg(q("#c-msg"), true, "저장했습니다 — 대시보드 보고서 설정은 대시보드를 다시 켤 때부터"); }
      catch (e) { K.msg(q("#c-msg"), false, e.message); }
    });

    // ── 도움말 — 봇 만들기 · 토큰 넣기 · 대화방 허용 · 명령 · 안 될 때 ──
    q("#c-help").onclick = async () => {
      const box = q("#c-help-box");
      if (!box.hidden) { box.hidden = true; return; }
      const h = await call("도움말");
      box.innerHTML = `<pre class="in2" style="height:auto;max-height:360px;overflow:auto;white-space:pre-wrap;padding:10px;font-size:12px;line-height:1.55">${esc(h.text)}</pre>
        <div class="row2"><button class="btn" data-copy="token">토큰 넣기 명령 복사</button><button class="btn" data-copy="update">서버 갱신 명령 복사</button><span class="msg" id="c-help-m"></span></div>`;
      box.onclick = async e => {
        const b = e.target.closest("[data-copy]"); if (!b) return;
        try { await navigator.clipboard.writeText(b.dataset.copy === "token" ? h.token_cmd : h.update_cmd); K.msg(q("#c-help-m"), true, `${b.dataset.copy === "token" ? "토큰 넣기" : "서버 갱신"} 명령을 복사했습니다 — 언레이드 터미널에 붙여넣으세요`); }
        catch (err) { K.msg(q("#c-help-m"), false, "복사 못 함: " + err.message); }
      };
      box.hidden = false;
    };

    // ── 서버 명령어 설정(텔레그램 봇) — 허용 대화방 · 명령 이름 · 기본값 → 저장하고 서버에 보내기 ──
    q("#c-bot").onclick = async () => {
      const box = q("#c-bot-box");
      if (!box.hidden) { box.hidden = true; return; }
      const b = await call("봇읽기");
      let 본 = [];
      const 종류 = { private: "개인", group: "단톡", supergroup: "단톡", channel: "채널" };
      const draw = () => {
        const 남은 = 본.filter(x => !b.allowed.includes(Number(x.id))).slice(0, 8);
        box.querySelector("#b-allow").innerHTML = b.allowed.length ? b.allowed.map(c => `<div class="row2"><code style="width:150px">✓ ${esc(c)}</code><span style="flex:1">${esc(b.names[String(c)] || "")}</span><button class="btn" data-del="${esc(c)}">빼기</button></div>`).join("")
          : `<div class="hint">(아직 없음 — 봇에게 말을 건 뒤 아래에서 고르세요)</div>`;
        box.querySelector("#b-seen").innerHTML = 남은.length ? 남은.map(x => `<div class="row2"><code style="width:150px">${esc(x.id)}</code><span style="flex:1;color:var(--ink2)">${esc(`${x.name || ""} (${종류[x.type] || ""}) · ${x.at || ""} · “${x.text || ""}”`.slice(0, 60))}</span><button class="btn" data-allow="${esc(x.id)}" data-name="${esc(x.name || "")}">허용</button></div>`).join("")
          : `<div class="hint">(없음)</div>`;
      };
      box.innerHTML = `<div class="card2" style="margin-top:10px"><h3>서버 명령어 설정 <small>텔레그램 봇</small><span style="flex:1"></span><span class="msg" id="b-st">… 서버에 묻는 중</span><button class="btn" id="b-re">새로고침</button></h3>
        <b>허용 대화방 — 봇은 여기 있는 대화방에만 답합니다</b><div id="b-allow"></div>
        <div class="hint">최근 말 건 대화방 (아직 허용 안 됨)</div><div id="b-seen"></div>
        <div class="row2"><span>chat_id 직접</span><input class="in2" id="b-id" style="width:160px" aria-label="chat_id"><button class="btn" id="b-add">더하기</button></div>
        <div class="row2"><b style="flex:1">명령 — 이름을 바꿀 수 있습니다</b><button class="btn" id="b-reset">이름 기본으로</button></div>
        <div class="hint">한글 이름 · 더 받을 말은 슬래시 없이 보내도 되는 말, 영문은 / 메뉴(소문자 · 숫자 · 밑줄). 원래 이름도 계속 받습니다.</div>
        <div style="display:grid;grid-template-columns:auto 110px 130px 1fr 1.3fr;gap:6px 8px;align-items:center;font-size:12.5px">
          <b>켬</b><b>한글 이름</b><b>영문 메뉴</b><b>더 받을 말 (쉼표로)</b><b>무엇</b>
          ${b.commands.map(c => `${K.sw(c.on, `data-cmd="${esc(c.key)}" ${c.key === "help" ? "disabled" : ""}`, c.ko)}
            <input class="in2" data-ko="${esc(c.key)}" value="${esc(c.ko)}" aria-label="한글 이름"><span class="row2" style="gap:2px"><span style="color:var(--acc2)">/</span><input class="in2" data-en="${esc(c.key)}" value="${esc(c.en)}" style="width:100%" aria-label="영문 메뉴"></span>
            <input class="in2" data-more="${esc(c.key)}" value="${esc(c.more)}" aria-label="더 받을 말"><span class="hint">${esc(c.desc)}</span>`).join("")}
        </div>
        <b>기본값 — 명령 뒤에 아무것도 안 붙였을 때</b>
        <div class="row2"><span style="width:60px">예측</span><div class="seg" data-g="forecast_hours">${["3", "6"].map(v => `<span data-v="${v}" class="${b.forecast_hours === v ? "on" : ""}">${v}시간</span>`).join("")}</div></div>
        <div class="row2"><span style="width:60px">종합</span><div class="seg" data-g="combo_pages">${["1", "2"].map(v => `<span data-v="${v}" class="${b.combo_pages === v ? "on" : ""}">${v}장</span>`).join("")}</div>
          <div class="seg" data-g="combo_theme">${[["", "서버 설정 화면"], ["light", "밝게"], ["dark", "어둡게"]].map(([v, t]) => `<span data-v="${v}" class="${b.combo_theme === v ? "on" : ""}">${t}</span>`).join("")}</div></div>
        <div class="row2"><span style="width:60px">특보</span><input class="in2" id="b-wrn" value="${esc(b.alert_wrn)}" style="width:160px" aria-label="특보 종류"><span class="hint">예) R,H 또는 호우,폭염 — 비우면 PC 특보이미지 옵션</span></div>
        <div class="row2" style="align-items:flex-start"><span style="width:60px">보내기</span><div class="seg" data-g="send_as" style="flex-wrap:wrap">${[["file", "원본 파일 (화질 그대로 · 눌러서 연다)"], ["preview", "텔레그램 미리보기 (바로 보이지만 다시 압축해 흐림)"], ["both", "둘 다"]].map(([v, t]) => `<span data-v="${v}" class="${b.send_as === v ? "on" : ""}">${t}</span>`).join("")}</div></div>
        <div class="hint">도움말(/help)은 늘 켜져 있습니다. 같은 그림은 2분 동안 다시 만들지 않습니다.</div>
        <div class="row2"><button class="btn pri" id="b-save">저장하고 서버에 보내기</button><span class="msg" id="b-m"></span></div></div>`;
      const bq = s => box.querySelector(s);
      draw();
      const refresh = async () => {
        K.msg(bq("#b-st"), null, "서버에 묻는 중");
        try { const r = await call("봇상태", url()); bq("#b-st").className = "msg"; bq("#b-st").style.color = r.on ? "var(--ok)" : r.ok ? "var(--warn)" : "var(--bad)"; bq("#b-st").textContent = (r.on ? "● " : "○ ") + r.msg; if (r.ok) { 본 = r.seen; draw(); } }
        catch (e) { K.msg(bq("#b-st"), false, e.message); }
      };
      box.onclick = e => {
        const t = e.target;
        if (t.closest("#b-re")) return refresh();
        const del = t.closest("[data-del]"); if (del) { b.allowed = b.allowed.filter(c => String(c) !== del.dataset.del); draw(); return; }
        const al = t.closest("[data-allow]");
        if (al) { const c = Number(al.dataset.allow); if (!b.allowed.includes(c)) b.allowed.push(c); if (al.dataset.name) b.names[String(c)] = al.dataset.name; draw(); K.msg(bq("#b-m"), null, "허용했습니다 — [저장하고 서버에 보내기]를 눌러야 서버에 적용됩니다"); return; }
        if (t.closest("#b-add")) {
          const s = bq("#b-id").value.trim();
          if (!/^-?\d+$/.test(s)) { K.msg(bq("#b-m"), false, "chat_id 는 숫자입니다(단톡방은 -100… 처럼 음수)"); return; }
          const c = Number(s); if (!b.allowed.includes(c)) b.allowed.push(c); bq("#b-id").value = ""; draw(); return;
        }
        if (t.closest("#b-reset")) {
          b.commands.forEach(c => { bq(`[data-ko="${c.key}"]`).value = c.ko0; bq(`[data-en="${c.key}"]`).value = c.en0; bq(`[data-more="${c.key}"]`).value = ""; });
          K.msg(bq("#b-m"), null, "이름을 기본으로 되돌렸습니다 — [저장하고 서버에 보내기]를 눌러야 적용됩니다"); return;
        }
        const sg = t.closest(".seg[data-g] span"); if (sg) sg.parentElement.querySelectorAll("span").forEach(x => x.classList.toggle("on", x === sg));
      };
      bq("#b-save").onclick = () => K.busy(bq("#b-save"), async () => {
        const g = k => bq(`.seg[data-g="${k}"] .on`)?.dataset.v ?? "";
        const 모은 = {
          allowed: b.allowed, names: b.names,
          commands: b.commands.map(c => ({ key: c.key, on: c.key === "help" || K.on(bq(`[data-cmd="${c.key}"]`)), ko: bq(`[data-ko="${c.key}"]`).value, en: bq(`[data-en="${c.key}"]`).value, more: bq(`[data-more="${c.key}"]`).value })),
          forecast_hours: g("forecast_hours") || "3", combo_pages: g("combo_pages") || "1", combo_theme: g("combo_theme"), alert_wrn: bq("#b-wrn").value, send_as: g("send_as") || "file",
        };
        K.msg(bq("#b-m"), null, "저장했습니다 — 서버로 보내는 중…");
        try { const [ok, t] = await call("봇저장", 모은, url()); K.msg(bq("#b-m"), ok, t); }
        catch (e) { K.msg(bq("#b-m"), false, "저장 안 함 — " + e.message.replace(/^\w+: /, "")); }
      });
      box.hidden = false;
      refresh();
    };
  },
};
