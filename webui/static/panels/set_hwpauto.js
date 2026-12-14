"use strict";
/* 설정 › 한글 조판 확장 — 한글(한컴오피스)이 깔린 윈도 PC 에서만 보인다(app/src/hwpjob.rs · jaenan-hwpauto).
   켜면 보고서를 만든 뒤 한글로 열어 다시 조판하고 hwp 로 저장한다. 한글이 없거나 실패하면 rhwp 결과 그대로. */
PANELS.set_hwpauto = {
  title: "한글 조판 확장", group: "설정", order: 45,
  async render(el, call) {
    const K = window.KIT, d = await call("읽기");
    el.innerHTML = K.card("한글 조판 확장", "이 PC 의 한글로 다시 조판", `<div class="row2"><div class="lab"><b>켜기</b>
          <small>보고서를 만든 뒤 한글로 열어 쪽을 다시 짜고 hwp 로 저장합니다(hwpx 는 옆에 .hwp). 한글이 멈추거나 실패하면 끄고 rhwp 결과를 그대로 둡니다. 보고서마다 몇 초 더 걸립니다.</small></div>
          ${K.sw(d.on, 'id="h-on"', "한글 조판 확장 켜기")}</div><span class="msg" id="h-onm"></span>`)
      + K.card("한글 연결 시험", "띄우기 → 보안 모듈 → 열기 → hwp · pdf 저장 → 끄기", `<div class="hint">견본 서식(상황판단회의)을 한글로 열어 저장해 봅니다. 단계마다 성공 · 실패와 걸린 시간을 보입니다. 파일 승인 창이 뜨면 보안 모듈(FilePathCheckerModule)이 등록되지 않은 것입니다.</div>
          <div class="row2"><button class="btn" id="h-test">한글 연결 시험</button><span class="msg" id="h-msg"></span></div>
          <div id="h-steps" style="font-family:var(--mono);font-size:12.5px;white-space:pre-wrap"></div>`);
    K.bind(el);
    const q = s => el.querySelector(s);
    q("#h-on").addEventListener("change", async () => {
      const on = K.on(q("#h-on"));
      try { await call("켜기", on); K.msg(q("#h-onm"), true, on ? "켰습니다 — 다음 보고서부터 한글로 다시 조판합니다" : "껐습니다 — rhwp 결과만 씁니다"); }
      catch (e) { q("#h-on").setAttribute("aria-checked", !on); K.msg(q("#h-onm"), false, `저장 실패 — ${e.message}`); }
    });
    q("#h-test").onclick = () => K.busy(q("#h-test"), async () => {
      K.msg(q("#h-msg"), null, "한글을 띄워 시험하는 중… (10초쯤)");
      q("#h-steps").textContent = "";
      const r = await call("시험").catch(e => ({ ok: false, err: e.message }));
      const steps = (r.steps || []).map(s => `${s.ok ? "✔" : "✘"} ${s.name.padEnd(12, " ")} ${String(s.ms).padStart(6, " ")} ms  ${s.msg || ""}`);
      q("#h-steps").textContent = steps.join("\n") + (r.out ? `\n\n출력 폴더: ${r.out}` : "");
      const sec = r.ms ? ` — ${(r.ms / 1000).toFixed(1)}초` : "";
      K.msg(q("#h-msg"), !!r.ok, r.ok ? `모두 성공${sec}` : `실패${sec}${r.err ? ` — ${r.err}` : ""}`);
    });
  },
};
