"use strict";
/* 설정 › API 키 — 값은 api_keys.txt 에만(코드에 안 남음), 저장하면 바로 적용. 가려서 보이고 [보기]로만. 파이썬 set_keys.py
   키 파일 위치 — 새로 깐 PC 는 설치 폴더 .gisang, 쓰던 PC 는 쓰던 자리 그대로. 파일 · 폴더를 골라 바꾼다(home.rs KeyPlace) */
PANELS.set_keys = {
  title: "API 키", group: "설정", order: 20,
  async render(el, call) {
    const K = window.KIT, [keys, at] = await Promise.all([call("읽기"), call("자리")]), sv = keys.find(k => k.via);   // sv = 당분간 서버 경유일 때 쓰는 열쇠
    const why = at.exists ? "이 파일을 쓰고 있습니다"
      : at.reading ? `아직 파일이 없어 지금은 ${at.reading} 을(를) 읽습니다. 아래 [키 저장]을 누르면 이 자리에 만듭니다`
      : "아직 파일이 없습니다. 이 자리에 넣거나, 아래 칸을 채우고 [키 저장]을 누르세요";
    el.innerHTML = K.card("키 파일 위치", at.chosen ? "직접 고른 위치" : at.is_fresh ? "기본 위치" : "쓰던 위치 그대로",
        `<div class="row2"><input class="in2" id="k-at" value="${esc(at.path)}" style="flex:1;min-width:0" spellcheck="false" aria-label="키 파일 위치" title="${esc(at.path)}">
          <button class="btn" id="k-file">파일 고르기</button><button class="btn" id="k-dir">폴더 고르기</button><button class="btn" id="k-open">폴더 열기</button></div>
        <span class="msg" id="k-at-m" style="white-space:pre-line"></span>
        <div class="hint">가진 키 파일을 바로 쓰려면 [폴더 열기]로 연 폴더에 api_keys.txt 를 넣으면 됩니다. 경로를 적고 Enter 를 눌러도 바뀝니다.</div>
        ${at.is_fresh && !at.chosen ? "" : `<div class="row2">${at.is_fresh ? "" : `<button class="btn" id="k-fresh" title="${esc(at.fresh)}">기본 위치로 바꾸기</button>`}${at.chosen ? `<button class="btn" id="k-undo">고른 위치 풀기</button>` : ""}</div>`}`)
      + K.card("API 키", "api_keys.txt", `<div class="hint">값은 위 키 파일에만 저장됩니다(코드에 남지 않음). 저장하면 재시작 없이 바로 적용됩니다.
        이 PC 에 띄운 대시보드는 [런처 끄기] → [런처 열기] 뒤에 새 키를 씁니다.</div>`
      + (sv ? K.via(sv.via, `기상 자료는 '${sv.label}'만 있으면 받습니다. 기상청 · 홍수통제소 키는 나스가 멈췄을 때 이 PC 가 직접 받는 데 쓰니 지우지 마세요.`) : "")
      + keys.map(k => `<div class="fld" style="grid-template-columns:170px 1fr auto"><label for="k-${esc(k.name)}">${esc(k.label)}</label>
          <input class="in2" type="password" id="k-${esc(k.name)}" data-n="${esc(k.name)}" value="${esc(k.value)}" autocomplete="off" spellcheck="false">
          <button class="btn" data-show="${esc(k.name)}" aria-label="${esc(k.label)} 보기">보기</button>
          <div class="hint" style="grid-column:2/-1">${esc(k.desc)}</div></div>`).join("")
      + `<div class="row2"><button class="btn pri" id="k-save">키 저장</button><button class="btn" id="k-test">연결 확인</button><span class="msg" id="k-msg"></span></div>`);
    const q = s => el.querySelector(s);
    K.msg(q("#k-at-m"), at.exists || undefined, why);
    let dirty = false;
    el.oninput = e => { if (e.target.dataset.n) dirty = true; };
    // 자리를 바꾸면 그 파일의 값으로 판을 다시 그린다
    const move = async (btn, to) => {
      if (dirty && !K.ask("저장하지 않은 키 입력이 사라집니다. 키 파일 위치를 바꿀까요?")) return;
      await K.busy(btn, async () => {
        try { await call("자리바꾸기", to); } catch (e) { K.msg(q("#k-at-m"), false, e.message.replace(/^\w+: /, "")); return; }
        await PANELS.set_keys.render(el, call);
      });
    };
    // 판을 연 뒤 키 파일이 생기거나 없어졌으면 다시 읽어 그린다 — 옛 빈 칸이 새로 넣은 파일을 덮지 않게
    const stale = async () => {
      const now = await call("자리");
      if (now.path === at.path && now.exists === at.exists) return false;
      await PANELS.set_keys.render(el, call);
      return true;
    };
    const seen = el._keysSeen = async () => {
      if (!el.isConnected || el._keysSeen !== seen) { window.removeEventListener("focus", seen); return; }
      if (!dirty) try { await stale(); } catch { }
    };
    window.addEventListener("focus", seen);
    const dir = at.path.replace(/[\\/][^\\/]*$/, "");
    q("#k-file").onclick = async () => { const f = await API.pick_file(dir, ["키 파일 (*.txt)", "모든 파일 (*.*)"]); if (f) move(q("#k-file"), f); };
    q("#k-dir").onclick = async () => { const f = await API.pick_folder(dir); if (f) move(q("#k-dir"), f); };
    q("#k-open").onclick = async () => { try { await call("폴더열기"); } catch (e) { K.msg(q("#k-at-m"), false, e.message.replace(/^\w+: /, "")); } };
    q("#k-at").onkeydown = e => { if (e.key === "Enter" && e.target.value.trim() && e.target.value.trim() !== at.path) { e.preventDefault(); move(null, e.target.value); } };
    if (q("#k-fresh")) q("#k-fresh").onclick = () => move(q("#k-fresh"), at.fresh);
    if (q("#k-undo")) q("#k-undo").onclick = () => move(q("#k-undo"), "");
    el.onclick = e => {
      const b = e.target.closest("[data-show]"); if (!b) return;
      const i = q(`#k-${CSS.escape(b.dataset.show)}`);
      i.type = i.type === "password" ? "text" : "password";
      b.textContent = i.type === "password" ? "보기" : "가리기";
    };
    const vals = () => Object.fromEntries([...el.querySelectorAll("input[data-n]")].map(i => [i.dataset.n, i.value.trim()]));
    q("#k-save").onclick = () => K.busy(q("#k-save"), async () => {
      try {
        if (q("#k-at").value.trim() !== at.path) { K.msg(q("#k-msg"), false, "적은 위치를 아직 바꾸지 않았습니다. 위치 칸에서 Enter 를 먼저 눌러 주세요"); return; }
        if (await stale()) { K.msg(q("#k-msg"), undefined, "그사이 키 파일이 바뀌어 다시 읽었습니다. 값을 확인하고 저장하세요"); return; }
        const said = await call("저장", vals());
        dirty = false;
        if (!at.exists) await PANELS.set_keys.render(el, call);   // 방금 만들었다 — 위치 줄을 새로
        K.msg(q("#k-msg"), true, said);
      } catch (e) { K.msg(q("#k-msg"), false, e.message.replace(/^\w+: /, "")); }
    });
    q("#k-test").onclick = () => K.busy(q("#k-test"), async () => {
      K.msg(q("#k-msg"), null, "확인 중…");
      try { const [ok, t] = await call("확인", vals().ORG_API_KEY || ""); K.msg(q("#k-msg"), ok, t); } catch (e) { K.msg(q("#k-msg"), false, e.message); }
    });
  },
};
