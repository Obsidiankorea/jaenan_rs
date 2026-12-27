"use strict";
/* 설정 › 업데이트 — GitHub 에서 최신 코드 받기(소스 판, git pull). 받은 뒤에는 다시 켜야 반영. 옛 전체설정 [업데이트]. 파이썬 set_update.py */
PANELS.set_update = {
  title: "업데이트", group: "설정", order: 50,
  async render(el, call) {
    const K = window.KIT;
    const st0 = await call("상태", false);
    if (!st0.available) {
      const ins = await call("설치판").catch(() => ({}));
      if (!ins.installed) {
        // Rust 판 개발 빌드(cargo 로 직접 만든 exe)는 git 을 당겨도 exe 가 바뀌지 않는다 — 다시 빌드하거나 설치판을 쓴다
        const why = ins.dev
          ? `직접 빌드한 개발판(${esc(ins.here || "")})은 스스로 새 판을 받지 않습니다 — 코드를 받아도 exe 는 다시 빌드해야 바뀝니다. 설치파일(JaenanGisang-win-Setup.exe)로 설치하면 켤 때마다 새 판을 받습니다.`
          : `이 판(exe)에는 git 저장소가 없어 여기서 받을 수 없습니다. 설치파일로 설치하면 새 판을 스스로 받습니다.`;
        el.innerHTML = K.card("업데이트", "", `<div class="hint">${why}</div>`);
        return;
      }
      // 설치판(Velopack) — 켤 때 뒤에서 확인해 받아 두고, 다음에 켤 때 바뀐다. 여기서는 지금 확인 · 바로 다시 켜기
      const 멈춤 = ins.held ? `<div class="hint" style="color:var(--warn)">이 판은 켤 때 새 판을 스스로 받지 않습니다(파이썬 판 되돌림 — 앱 폴더 update_hold.txt). [지금 확인]을 누르면 받습니다 — 그 새 판이 Rust 판이면 Rust 판으로 돌아갑니다.</div>` : "";
      el.innerHTML = K.card("업데이트", "설치판", `<div class="hint">켤 때마다 새 판을 확인해 받아 둡니다 — 다음에 켤 때 바뀝니다. 설정 · 기록은 그대로 넘어갑니다.</div>${멈춤}
          <div style="font-family:var(--mono);font-size:12.5px">지금 판  ${esc(ins.here || "?")}</div>
          <div class="row2"><button class="btn" id="v-chk">지금 확인</button><button class="btn pri" id="v-go" hidden>다시 켜서 바꾸기</button><span class="msg" id="v-msg"></span></div>`)
        + K.card("받는 곳", "", `<div class="hint">앱 업데이트와 대시보드 [런처 열기] 묶음을 어디서 먼저 받을지 — 먼저 고른 곳이 안 되면 다른 곳에서 받습니다. 행망에서 github.com 이 막히면 NAS 를 쓰세요.</div>
          <div class="seg" id="v-src" style="display:grid"><span data-v="nas" tabindex="0">NAS 먼저 (기본)<br><small class="hint" id="v-nas"></small></span><span data-v="github" tabindex="0">GitHub 먼저<br><small class="hint">공개 배포 저장소(github.com)</small></span></div>
          <span class="msg" id="v-srcm"></span>`)
        + K.card("테스트판", "", `<label class="row2" style="gap:8px;cursor:pointer"><input type="checkbox" id="v-test"> <b>테스트판 미리 받기</b></label>
          <div class="hint">켜면 정식판보다 먼저 나온 시험용 판(개발 중인 기능)도 받습니다 — 정식판과 테스트판 중 더 새 것을 받습니다. 문제가 있으면 끄고 [지금 확인]을 누르세요: 테스트판이 깔려 있으면 정식 최신판으로 <b>되돌려</b> 깝니다(판 번호가 더 낮아도).</div>
          <span class="msg" id="v-testm"></span>`);
      const q = s => el.querySelector(s);
      const src = await call("출처읽기").catch(() => ({ v: "nas" }));
      q("#v-nas").textContent = `${src.nas || "기상 서버"} — 기상 서버가 GitHub 릴리즈를 받아 둔 것`;
      const drawSrc = v => q("#v-src").querySelectorAll("[data-v]").forEach(x => x.classList.toggle("on", x.dataset.v === v));
      drawSrc(src.v);
      q("#v-test").checked = !!src.test;
      q("#v-test").onchange = async () => {
        const on = q("#v-test").checked;
        try { await call("테스트판", on); K.msg(q("#v-testm"), true, on ? "테스트판도 받습니다 — [지금 확인]을 누르면 바로 봅니다" : "정식판만 받습니다 — 테스트판이 깔려 있으면 [지금 확인]으로 정식판으로 되돌립니다"); }
        catch (e) { q("#v-test").checked = !on; K.msg(q("#v-testm"), false, `저장 실패 — ${e.message}`); }
      };
      q("#v-src").querySelectorAll("[data-v]").forEach(x => x.onclick = async () => {
        try { const r = await call("출처", x.dataset.v); drawSrc(r.v); K.msg(q("#v-srcm"), true, r.v === "nas" ? "NAS 먼저 받습니다" : "GitHub 먼저 받습니다"); }
        catch (e) { K.msg(q("#v-srcm"), false, `저장 실패 — ${e.message}`); }
      });
      q("#v-chk").onclick = () => K.busy(q("#v-chk"), async () => {
        K.msg(q("#v-msg"), null, "확인하는 중… (새 판이 있으면 받기까지 몇 분)");
        const r = await call("새판확인").catch(e => ({ state: "error", err: e.message }));
        const from = r.src ? ` (${r.src}에서)` : "";
        const tw = r.test_err ? ` · 테스트판은 못 물음(${String(r.test_err).slice(0, 80)})` : r.stable_err ? ` · 정식판은 못 물음(${String(r.stable_err).slice(0, 80)})` : "";
        if (r.state === "ready") { K.msg(q("#v-msg"), true, r.back ? `정식판 ${r.ver} 로 되돌릴 준비가 됐습니다${from} — [다시 켜서 바꾸기]` : `새 ${r.test ? "테스트판" : "판"} ${r.ver} 를 받아 두었습니다${from}${tw}`); q("#v-go").hidden = false; }
        else if (r.state === "none") K.msg(q("#v-msg"), true, `최신입니다${from}${tw}`);
        else K.msg(q("#v-msg"), false, `확인 실패 — ${String(r.err || r.state).slice(0, 260)} (모르는 것이지 최신이 아닙니다)`);
      });
      q("#v-go").onclick = () => { if (K.ask("새 판으로 바꾸고 다시 켭니다. 만드는 중인 보고서가 있으면 끊깁니다.\n\n계속할까요?")) { K.msg(q("#v-msg"), null, "다시 켜는 중…"); call("다시켜기"); } };
      return;
    }
    el.innerHTML = K.card("업데이트", "GitHub", `<div class="hint">GitHub 에서 최신 코드를 받습니다. 받은 뒤에는 프로그램을 다시 켜야 반영됩니다.</div>
        <div id="u-here" style="font-family:var(--mono);font-size:12.5px;white-space:pre-wrap"></div>
        <div id="u-state" class="msg" style="font-size:13px"></div><div id="u-note" class="hint" style="white-space:pre-wrap"></div>
        <div class="row2"><button class="btn" id="u-chk">확인</button><button class="btn pri" id="u-pull" disabled>받기</button><span class="msg" id="u-msg"></span></div>`);
    const q = s => el.querySelector(s);
    const paint = st => {
      const h = st.here || {};
      q("#u-here").textContent = `지금 버전  ${h.sha || "?"}  (${h.at || ""})\n           ${(h.subject || "").slice(0, 60)}`;
      let note = "";
      if (st.error) { K.msg(q("#u-state"), false, `확인 실패 — ${String(st.error).slice(0, 90)}`); note = "인터넷이 막혀 있을 수 있습니다. '모르는 것'이지 '최신'이 아닙니다."; q("#u-pull").disabled = true; }
      else if (st.behind) { K.msg(q("#u-state"), null, `새 버전 ${st.behind}개가 있습니다`); note = (st.incoming || []).slice(0, 5).map(l => "  · " + l).join("\n"); q("#u-pull").disabled = false; }
      else if (st.checked_at) { K.msg(q("#u-state"), true, `최신입니다  (${st.checked_at} 확인)`); q("#u-pull").disabled = true; }
      else { K.msg(q("#u-state"), undefined, "[확인]을 누르면 새 버전이 있는지 봅니다"); q("#u-pull").disabled = true; }
      // 이 저장소는 늘 고친 파일이 많다 — 겹치면 받기가 실패하므로 미리 알린다
      if (st.dirty) {
        const py = st.dirty_files || [], more = st.dirty > py.length ? ` 외 ${st.dirty - py.length}개` : "";
        q("#u-msg").className = "msg"; q("#u-msg").style.color = "var(--warn)";
        q("#u-msg").textContent = `이 PC 에서 고친 파일 ${st.dirty}개 — 새 버전과 겹치는 서식은 백업하고 받습니다(코드가 겹치면 안 받음)`;
        if (py.length) note = (note ? note + "\n" : "") + "  고친 파이썬: " + py.slice(0, 6).join(", ") + more;
      } else q("#u-msg").textContent = "";
      q("#u-note").textContent = note;
    };
    paint(st0);
    q("#u-chk").onclick = () => K.busy(q("#u-chk"), async () => {
      K.msg(q("#u-msg"), null, "확인 중…");
      try { paint(await call("상태", true)); } catch (e) { K.msg(q("#u-msg"), false, `확인 실패: ${e.message}`); }
    });
    q("#u-pull").onclick = async () => {
      if (!K.ask("GitHub 에서 최신 코드를 받습니다.\n\n이 PC 에서 고친 서식이 새 버전과 겹치면 _받기전백업 폴더에 두고 새 버전으로 받습니다. 코드가 겹치면 받지 않습니다.\n(그때는 아무것도 바뀌지 않습니다)\n\n계속할까요?")) return;
      q("#u-pull").disabled = true;
      await K.busy(q("#u-chk"), async () => {
        K.msg(q("#u-msg"), null, "받는 중…");
        let r;
        try { r = await call("받기"); } catch (e) { K.msg(q("#u-msg"), false, `받기 실패: ${e.message}`); return; }
        if (!r.ok) {
          K.msg(q("#u-msg"), false, "받지 못했습니다 — 아무것도 바뀌지 않았습니다");
          q("#u-note").textContent = String(r.error || "").slice(0, 400) + "\n\n이 PC 에서 고친 파일이 새 버전과 겹치면 이렇게 됩니다. 먼저 고친 것을 커밋하거나 되돌린 뒤 다시 받으세요.";
          return;
        }
        const n = (r.changed || []).length;
        if (!n) { K.msg(q("#u-msg"), true, r.note || "이미 최신입니다"); return; }
        paint(await call("상태", false));
        K.msg(q("#u-msg"), true, `${n}개 파일을 받았습니다${r.restart ? " — 프로그램을 껐다 켜야 반영됩니다" : ""}`);
      });
    };
  },
};
