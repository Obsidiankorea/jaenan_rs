"use strict";
/* 카톡보고 옵션 서랍 — 옛 ⚙(시군별 누적강수량 · 기간 시작 · 강수량 기준) + 줄 옆 [05시 대기] · [스방 강우] */
PANELS.opt_kakao = {
  title: "카톡보고 옵션",
  async render(el, call) {
    const d = await call("읽기"), v = d.v;
    const 오늘 = OPT.ymdh(OPT.base()).replace(/\D/g, "").slice(0, 8);   // 기간 시작은 적은 그날 카톡에만 — 숨은 칸에 날을 함께 저장한다
    let h = OPT.card("강수량", "",
      OPT.sw("do_precip", v.do_precip !== false, "시군별 누적강수량 넣기")
      + OPT.line(OPT.txt("기간 시작"), OPT.dt("kk_start", v.kk_start_day === 오늘 ? v.kk_start : "", { def: OPT.daysStart(2), hh: true, label: "기간 시작" }), `<input type="hidden" data-k="kk_start_day" value="${오늘}">`, OPT.txt(`~ ${OPT.ymdh(OPT.base())}시(기준 일시)`))
      + OPT.hint("비우면 전일 00시부터. 끝은 왼쪽 위 기준 일시입니다. 바꾼 시작은 오늘만 쓰고 내일은 다시 전일 00시부터입니다."));
    // 예비특보 줄 — 발표 · 발효 시각이 둘 다 붙어 보고서에 옮기기엔 길다(사용자 2026-12-20). 켜면 발효 시각만
    h += OPT.card("특보", "", OPT.sw("kakao_pre_no_fc", !!v.kakao_pre_no_fc, "예비특보 발표 시각 빼기", "켜면 예비특보 줄은 발효 시각만 — 예) (발효: 12/17 05:58)"));
    if (BJ) h += OPT.card("강수량 기준", "", OPT.radio("precip_src", v.precip_src || "aws", [
      ["aws", "AWS 기준 강수량", "기상청 대표지점"], ["avg", "평균강수량", "스마트 통합 방재시스템"],
      ["both", "둘 다 병기", "예) 창원: 평균 12.5 / AWS 10.2"]]) + OPT.warn((d.warn || {}).precip) + OPT.hint("관측망이 달라 값이 다릅니다. 스방은 내부망에 닿아야 합니다."));
    if (false) h += OPT.card("05시 대기", "줄 옆 단추", OPT.sw("wait_0500", !!v.wait_0500, "05시 정시 기온·특보가 올라온 뒤 작성",
      "05:59 까지 누르면 기준을 05:00 으로 맞추고, 05시 전에는 기다렸다가 30초마다 확인(최대 15분). 특보는 그 뒤에 조회해 05시 발효분까지 들어갑니다."));
    if (d.bangjae) h += OPT.card("스방 강우", "별도 프로그램", OPT.line(`<button type="button" class="btn" data-o="bangjae">스방 강우 보고서 열기</button>`, `<span class="msg" data-o-msg></span>`)
      + OPT.hint("경남 스마트 통합 방재시스템 강우 보고서(내부망 — 시군 관측망 기준). 기상청 AWS 와 관측망이 달라 값이 다릅니다."));
    el.innerHTML = h;
    OPT.wire(el);
    el.querySelector('[data-o="bangjae"]')?.addEventListener("click", async () => {
      const m = el.querySelector("[data-o-msg]");
      try { await call("스방열기"); m.className = "msg ok"; m.textContent = "창을 띄웠습니다"; }
      catch (e) { m.className = "msg bad"; m.textContent = `못 열었습니다 — ${e.message} (설정 › 연결 프로그램에서 스방 폴더)`; }
    });
    return { save: () => call("저장", OPT.read(el)) };
  },
};
