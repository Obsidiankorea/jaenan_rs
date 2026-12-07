"use strict";
/* 특보이미지 옵션 서랍 — 옛 ⚙(특보종류 고르기 · 발효만 · 발효예정 · 예비특보 지도 · 3일 기온표 · 지역 축약) + 줄 옆 [빠른확인] */
PANELS.opt_alertimg = {
  title: "특보이미지 옵션",
  async render(el, call) {
    const d = await call("읽기"), v = d.v;
    const sel = String(v.alert_image_wrn || "").split(",").filter(Boolean);
    let h = OPT.card("특보종류", "여러 개", OPT.tags("alert_image_wrn", sel, d.codes.map(([c, n]) => [c, `${n}(${c})`]))
      + `<div class="row2 oline"><button type="button" class="btn" data-o="all">전체</button><button type="button" class="btn" data-o="none">해제</button></div>`
      + OPT.hint(`지도 기준: ${d.valid_only ? "발효기준(현재 발효 중)" : "발표기준(예정 포함)"}${d.valid_only && d.soon ? ` · 곧 발효 ${d.soon}시간 포함` : ""} — 설정 › 일반에서 바꿉니다`));
    h += OPT.card("넣을 것", "",
      OPT.sw("alert_only_active", v.alert_only_active !== false, "현재 발효 중인 특보만 출력", "발효 없는 종류는 제외")
      + OPT.sw("alert_show_pending", v.alert_show_pending !== false, "발효 예정 특보 별도 표시", "파란 *발효예정 줄, 집계 제외")
      + OPT.sw("alert_image_prelim", v.alert_image_prelim !== false, "예비특보 지도 포함", "날씨누리, 목록도 함께")
      + OPT.sw("temp_table", v.temp_table !== false, "3일 기온표 이미지 함께 생성", "시군별 최고기온, 색조")
      + OPT.line(OPT.txt("└ 대표지점 외 AWS"), OPT.inp("temp_extra_n", v.temp_extra_n ?? 6, { type: "number", w: 60, min: 0, max: 20, label: "대표지점 외 AWS 개수" }), OPT.txt("개")));
    h += OPT.card("지역 축약", "", OPT.line(`<button type="button" class="sw2" role="switch" data-k="alert_compact" aria-checked="${!!v.alert_compact}" aria-label="지역 축약"></button>`,
      OPT.txt("제외"), OPT.inp("alert_compact_threshold", v.alert_compact_threshold ?? 5, { type: "number", w: 60, min: 0, label: "제외 개수" }), OPT.txt("개 이하면 '전 시군(제외:…)'")));
    if (d.quick) h += OPT.card("빠른확인", "줄 옆 단추", OPT.line(`<button type="button" class="btn" data-o="quick">지금 특보 지도 열기</button>`, `<span class="msg" data-o-msg></span>`)
      + OPT.hint("특보가 바뀌지 않았으면 저장된 그림을 즉시 열고, 바뀌었으면 새로 만들어 갱신합니다(감시모드 특보 감시가 켜져 있으면 미리 갱신)."));
    el.innerHTML = h;
    const sync = () => el.querySelector('[data-k="temp_extra_n"]').closest(".row2").classList.toggle("off", !OPT.val(el, "temp_table"));
    OPT.wire(el, sync); sync();
    el.addEventListener("click", async e => {
      const b = e.target.closest("[data-o]"); if (!b) return;
      if (b.dataset.o === "all" || b.dataset.o === "none")
        el.querySelectorAll('[data-k="alert_image_wrn"] span').forEach(s => { s.classList.toggle("on", b.dataset.o === "all"); s.setAttribute("aria-checked", b.dataset.o === "all"); });
      if (b.dataset.o === "quick") {
        const m = el.querySelector("[data-o-msg]"); m.className = "msg"; m.textContent = "특보 상태 확인 중…"; b.disabled = true;
        try { const r = await call("빠른확인"); m.className = "msg ok"; m.textContent = r.how === "empty" ? "현재 발효 중인 특보가 없습니다" : r.how === "stale" ? "특보 조회 실패 — 저장된 그림을 열었습니다" : r.how === "fail" ? "특보 조회 실패 — 저장된 그림도 없습니다" : r.how === "cached" ? "바뀐 것 없음 — 저장된 그림을 열었습니다" : "새로 만들어 열었습니다"; }
        catch (err) { m.className = "msg bad"; m.textContent = err.message; }
        b.disabled = false;
      }
    });
    return { save: () => call("저장", OPT.read(el)) };
  },
};
