"use strict";
/* 기상상황보고 · 일일상황보고 옵션 서랍 — 옛 ⚙(plugins/_hwp_options.py)의 칸 전부 + 기상상황보고 줄 옆 [17시 대기].
   기상상황보고 서식에는 강수량 칸이 없어 강수량 묶음은 일일상황보고에만(옛 창과 같다). */
(() => {
  function hwpRender(task) {
    return async (el, call) => {
      const d = await call("읽기"), v = d.v, 강수 = task === "daily", W = d.warn || {};
      const wk = `wicon_${task}`;
      // 제목 · 날짜는 기준 일시로 자동(옵션 없음). 옛 '문서 — 새로/열린 문서 수정'(hwp_open_mode)은 Rust 판이 쓰지 않아 뺐다
      let h = OPT.card("날씨 칸", "+1w1 ~ +10w",
        // 기본은 아이콘(서버 local.rs 도 값이 없으면 icon)
        OPT.line(`<div class="rads">${OPT.radio(wk, v[wk] || "icon", [["icon", "아이콘"], ["text", "글자"]])}</div>`,
          OPT.txt("높이"), OPT.inp("wicon_mm", v.wicon_mm ?? 8, { type: "number", w: 56, min: 3, max: 30, label: "아이콘 높이(mm)" }), OPT.txt("mm"))
        + OPT.hint("아이콘 = 시군이 가장 많은 날씨(같으면 더 흐리거나 비 오는 쪽) · 글자 = 예: 맑음10,구름많음8 · 가끔 비·한때 비는 한 아이콘으로 묶어 셉니다 · 칸 끝 2(밤)의 맑음·구름많음은 밤 그림"));
      if (!강수) h += OPT.card("강수량", "", OPT.hint("기상상황보고 서식에는 강수량 칸이 없어 강수량은 조회하지 않습니다."));
      else {
        const 기본시작 = OPT.daysStart(2);
        h += OPT.card("강수량", "[1강]~[18강]",
          OPT.sw("do_precip", v.do_precip !== false, "강수량 입력")
          + OPT.line(OPT.txt("기간 시작"), OPT.inp("precip_start", v.precip_start || 기본시작, { w: 150, ph: "YYYY-MM-DD HH", label: "기간 시작" }), OPT.txt(`~ ${OPT.ymdh(OPT.base6())}시(06시 기준)`))
          + OPT.line(OPT.txt("빠른 설정"), OPT.sel("precip_days", String(v.precip_days ?? 2), [["1", "하루(오늘 00시~)"], ["2", "이틀(전일 00시~)"], ["3", "3일(그제 00시~)"], ["0", "직접 입력"]], 170, "강수 기간 빠른 설정"))
          + OPT.hint("비우면 전일 00시부터. 끝은 기준 일시 앞의 06시(일일상황보고는 06시 자료)입니다. 빠른 설정을 고르면 열 때마다 그 날수로 다시 계산합니다.")
          + OPT.line(OPT.txt("자료"), `<div class="rads">${OPT.radio("daily_rain_src", v.daily_rain_src || (v.rain_report_basis === false ? "kma" : "bangjae"), [
              ["bangjae", "스방"], ["kma", "기상청 AWS"]])}</div>`)
          + OPT.hint("스방 = [보고서 › 강우/강풍] 화면 그대로(시·군별 기간누적, 다우지점 순위 3곳, 기간 시작은 날짜만) · 행망(스방)에 닿지 않으면 그때만 자동으로 기상청 AWS. 기상청 AWS = 대표지점 강수량 · 다우지점(아래 출처 · 개수 옵션)")
          + (BJ ? "" : OPT.hint("지금 이 PC 는 스방에 닿지 않아 기상청 AWS 로 들어갑니다(행망에서는 스방)."))
          + ((BJ ? OPT.warn(W.basis) : "")   // 스방 옵션은 이 PC 가 스방에 닿지 않아도 보인다(행망 PC 에서 쓸 값을 미리 고른다 · 사용자 2026-12-13)
          + `<div class="ogrp-src">${OPT.radio("precip_src", v.precip_src || "aws", [["aws", "AWS 기준 강수량", "기상청 대표지점"], ["avg", "평균강수량", "스마트 통합 방재시스템"], ["both", "둘 다 병기", "HWP 서식은 칸이 하나라 평균값으로 들어갑니다(병기는 카톡보고에서만 나뉨)"]])}</div>`
          + OPT.hint("관측망이 달라 값이 다릅니다.")));
      }
      h += OPT.card("다우지점", "[다우지점] 필드",
        `<div class="ogrp-daw">${OPT.radio("daw_src", v.daw_src || "kma", [["kma", "기상청 AWS 만", "경남 53개소 · 기존 방식"], ["bangjae", "스방 데이터", "265개소 · AWS 없는 지점까지"]]) + (BJ ? OPT.warn(W.daw) : "")}`
        + OPT.line(OPT.txt("시군당"), OPT.inp("daw_per_sigun", v.daw_per_sigun ?? 2, { type: "number", w: 64, min: 1, label: "시군당 다우지점 수" }), OPT.txt("개, 전체"), OPT.inp("daw_total", v.daw_total ?? 10, { type: "number", w: 64, min: 1, label: "전체 다우지점 수" }), OPT.txt("개소까지")) + `</div>`
        + `<div class="msg ok" id="o-rrb" hidden>↑ 스방 강우/강풍이라 스방 화면의 다우지점 3곳이 들어갑니다</div>`
        + OPT.hint("스방은 하루씩 나눠 받아 합산하므로 기간이 길면 몇 초 더 걸립니다." + (BJ ? "" : " 지금 이 PC 는 스방에 닿지 않아 스방을 고르면 기상청 AWS 로 들어갑니다.")));
      if (강수) {                                        // 웹(서버판)도 — 고르기 창은 서버에 받아 둔 · 올린 파일로(server/src/dailyweb.rs)
        const pick = (id, what) => `<div class="row2 oline"><button type="button" class="btn sm" data-dpick>고르기 · 미리보기</button><span class="otxt" id="${id}"></span></div>`
          + OPT.hint(`${what} 한 창에서 고르고 오른쪽에 보고서 모양으로 봅니다. 그날 한 번 고르면 [만들기]는 다시 묻지 않고, 고르지 않으면 그날 파일을 찾거나 누리집에서 받아 넣습니다.`);
        h += OPT.card("1쪽 — 상황처리현황 · 사건 · 사고", "소방", pick("p1-name", "경남소방 「소방활동 일일상황보고」 사건 · 사고를"));
        h += OPT.card("2쪽 만들기", "[예방활동] 칸", OPT.sw("p2_on", v.p2_on !== false, "2쪽 만들기", "끄면 2쪽을 지웁니다. 글꼴은 전부 휴먼명조 13pt"));
        h += OPT.card("① 재난대응 훈련 · 점검", "",
          OPT.line(OPT.txt("NDMS 훈련"), OPT.inp("p2_ndms_kind", v.p2_ndms_kind || "한파", { w: 90, label: "훈련 종류" }),
            OPT.inp("p2_ndms_time", v.p2_ndms_time || "11:00", { w: 64, label: "훈련 시각" }),
            OPT.inp("p2_ndms_sigun", v.p2_ndms_sigun || "", { w: 170, ph: "비우면 요일 차례", label: "훈련 시군" }))
          + OPT.hint("날짜는 보고일 전날 · 시군은 요일 차례(월 창원·진주·통영 … 금 남해·하동·산청, 주말은 훈련 줄 없음) · PS-LTE 점검 줄은 고정"));
        h += OPT.card("② 기타 조치사항", "", OPT.inp("p2_etc", v.p2_etc || "", { w: 430, ph: "예) 도로 결빙 관련 교통안전 모니터링 철저 …", label: "기타 조치사항" }));
        h += OPT.card("③④ 행안부 대처상황 · 국내 주요 사고", "행안부", pick("p2-name", "행안부 「국민 안전관리 일일상황(06시)」 대처상황 · 주요 사고를"));
      }
      h += OPT.card("특보 지역 축약", "",
        OPT.line(`<button type="button" class="sw2" role="switch" data-k="hwp_alert_compact" aria-checked="${!!v.hwp_alert_compact}" aria-label="특보 지역 축약"></button>`,
          OPT.txt("제외"), OPT.inp("hwp_alert_compact_threshold", v.hwp_alert_compact_threshold ?? 5, { type: "number", w: 60, min: 0, label: "제외 개수" }), OPT.txt("개 이하면 '전 시군(제외:…)'")));
      h += OPT.card("예비특보", "[특보] 칸",
        OPT.sw(`alert_pre_${task}`, !!v[`alert_pre_${task}`], "예비특보 포함", "특보와 같은 꼴로 특보 줄 아래에 — 예) <호우예비특보2개시군> 김해, 양산 예상 8/16 오후(12~18시). 발표된 특보가 없으면 '기상특보 없음' 다음 줄에. 끄면 예비특보는 넣지 않습니다."));
      if (task === "weather" && d.wait1700)
        h += OPT.card("17시 대기", "줄 옆 단추", OPT.sw("wait_1700", !!v.wait_1700, "17시 발표 자료를 기다린 뒤 작성", "최대 60분, 1분마다 확인 — 끄면 기다리지 않는다"));
      el.innerHTML = h;
      /* 1쪽 소방 · ③④ 행안부 — 고르기 창(app.js dailyDlg). 고른 파일 이름만 보인다 */
      const nm = x => x && !x.startsWith("skip:") ? x.split(/[\\/]/).pop() : x ? "소방 없이(견본 그대로)" : "고른 파일 없음 — 만들 때 그날 파일을 찾거나 받습니다";
      const names = () => { const a = el.querySelector("#p1-name"), b = el.querySelector("#p2-name"); if (a) a.textContent = nm(v.p1_fire); if (b) b.textContent = nm(v.p2_mois); };
      names();
      el.querySelectorAll("[data-dpick]").forEach(b => b.addEventListener("click", async () => {
        if (!window.dailyPick) return;
        await window.dailyPick();
        try { const r = await API.p("opt_daily", "읽기", []); if (r?.ok) Object.assign(v, r.v?.v || {}); } catch { }
        names();
        window.MG?.live?.(false);                          // 고른 소방 · 행안부로 오른쪽 실시간 다시
      }));
      const sync = () => {                                // 강우/강풍 보고서 기준이면 출처 · 다우지점 고르기를 흐리게(옛 _보고서따라)
        if (강수) {
          const on = OPT.val(el, "daily_rain_src") === "bangjae" && BJ;
          OPT.dim([...el.querySelectorAll(".ogrp-src input, .ogrp-daw input")], on);
          el.querySelector("#o-rrb").hidden = !on;
        }
      };
      let lastDays = String(v.precip_days ?? 2);
      OPT.wire(el, () => {
        if (강수) {                                       // 빠른 설정을 바꾸면 그 날수로 기간 시작을 채운다
          const dd = OPT.val(el, "precip_days");
          if (dd !== lastDays) { lastDays = dd; if (dd !== "0") OPT.set(el, "precip_start", OPT.daysStart(dd)); }
        }
        sync();
      });
      if (강수 && lastDays !== "0") OPT.set(el, "precip_start", OPT.daysStart(lastDays));   // 열 때 다시 계산(날짜가 굳지 않게)
      sync();
      return { save: () => call("저장", OPT.read(el)) };
    };
  }
  PANELS.opt_weather = { title: "기상상황보고 옵션", render: hwpRender("weather") };
  PANELS.opt_daily = { title: "일일상황보고 옵션", render: hwpRender("daily") };
})();
