"use strict";
/* 설정 › API 키 — 값은 api_keys.txt 에만(코드에 안 남음), 저장하면 바로 적용. 가려서 보이고 [보기]로만. 파이썬 set_keys.py */
PANELS.set_keys = {
  title: "API 키", group: "설정", order: 20,
  async render(el, call) {
    const K = window.KIT, keys = await call("읽기"), sv = keys.find(k => k.via);   // sv = 당분간 서버 경유일 때 쓰는 열쇠
    el.innerHTML = K.card("API 키", "api_keys.txt", `<div class="hint">값은 api_keys.txt 에만 저장됩니다(코드에 남지 않음). 저장하면 재시작 없이 바로 적용됩니다.
        연결 프로그램은 각자 제 키 파일을 씁니다(대시보드 = 그 폴더의 config\\api_keys.txt).</div>`
      + (sv ? K.via(sv.via, `기상 자료는 '${sv.label}'만 있으면 받습니다. 기상청 · 홍수통제소 키는 그대로 두었다가 풀리면 다시 씁니다.`) : "")
      + keys.map(k => `<div class="fld" style="grid-template-columns:170px 1fr auto"><label for="k-${esc(k.name)}">${esc(k.label)}</label>
          <input class="in2" type="password" id="k-${esc(k.name)}" data-n="${esc(k.name)}" value="${esc(k.value)}" autocomplete="off" spellcheck="false">
          <button class="btn" data-show="${esc(k.name)}" aria-label="${esc(k.label)} 보기">보기</button>
          <div class="hint" style="grid-column:2/-1">${esc(k.desc)}</div></div>`).join("")
      + `<div class="row2"><button class="btn pri" id="k-save">키 저장</button><button class="btn" id="k-test">연결 확인</button><span class="msg" id="k-msg"></span></div>`);
    const q = s => el.querySelector(s);
    el.addEventListener("click", e => {
      const b = e.target.closest("[data-show]"); if (!b) return;
      const i = q(`#k-${CSS.escape(b.dataset.show)}`);
      i.type = i.type === "password" ? "text" : "password";
      b.textContent = i.type === "password" ? "보기" : "가리기";
    });
    const vals = () => Object.fromEntries([...el.querySelectorAll("input[data-n]")].map(i => [i.dataset.n, i.value.trim()]));
    q("#k-save").onclick = () => K.busy(q("#k-save"), async () => {
      try { K.msg(q("#k-msg"), true, await call("저장", vals())); } catch (e) { K.msg(q("#k-msg"), false, e.message.replace(/^\w+: /, "")); }
    });
    q("#k-test").onclick = () => K.busy(q("#k-test"), async () => {
      K.msg(q("#k-msg"), null, "확인 중…");
      try { const [ok, t] = await call("확인", vals().ORG_API_KEY || ""); K.msg(q("#k-msg"), ok, t); } catch (e) { K.msg(q("#k-msg"), false, e.message); }
    });
  },
};
