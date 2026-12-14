"use strict";
/* 기상상황보고 · 일일상황보고 옵션 서랍 — 옛 ⚙(plugins/_hwp_options.py)의 칸 전부 + 기상상황보고 줄 옆 [17시 대기].
   기상상황보고 서식에는 강수량 칸이 없어 강수량 묶음은 일일상황보고에만(옛 창과 같다). */
(() => {
  function hwpRender(task) {
    return async (el, call) => {
      const d = await call("읽기"), v = d.v, 강수 = task === "daily", W = d.warn || {};
      const wk = `wicon_${task}`;
      // 제목 · 날짜는 기준 일시로 자동(옵션 없음). 옛 '문서 — 새로/열린 문서 수정'(hwp_open_mode)은 Rust 판이 쓰지 않아 뺐다
      // 짧게(사용자 2026-12-14) — 예비특보는 맨 위 한 줄, 나머지는 한 줄 요약(접힘) · 눌러 펼쳐 고친다
      const pk = `alert_pre_${task}`;
      let h = `<section class="card2 otop">${OPT.sw(pk, v[pk] !== false, "예비특보 포함", "특보 줄 아래에 같은 꼴로 — 예) <호우예비특보2개시군> 김해, 양산 예상 8/16 오후. 끄면 넣지 않습니다.")}</section>`;
      h += OPT.fold("날씨 칸", "wx",
        OPT.line(`<div class="rads">${OPT.radio(wk, v[wk] || "icon", [["icon", "아이콘"], ["text", "글자"]])}</div>`,
          OPT.txt("높이"), OPT.inp("wicon_mm", v.wicon_mm ?? 8, { type: "number", w: 56, min: 3, max: 30, label: "아이콘 높이(mm)" }), OPT.txt("mm"))
        + OPT.hint("아이콘 = 시군이 가장 많은 날씨(같으면 더 흐리거나 비 오는 쪽) · 글자 = 예: 맑음10,구름많음8"));
      if (강수) {
        const 기본시작 = OPT.daysStart(2);
        h += OPT.fold("강수량", "rain",
          OPT.sw("do_precip", v.do_precip !== false, "강수량 입력")
          + OPT.line(OPT.txt("자료"), `<div class="rads">${OPT.radio("daily_rain_src", v.daily_rain_src || (v.rain_report_basis === false ? "kma" : "bangjae"), [["bangjae", "스방"], ["kma", "기상청 AWS"]])}</div>`)
          + OPT.line(OPT.txt("기간 시작"), OPT.dt("precip_start", v.precip_start || 기본시작, { hh: true, label: "기간 시작" }), OPT.txt(`~ ${OPT.ymdh(OPT.base6())}시`))
          + OPT.line(OPT.txt("빠른 설정"), OPT.sel("precip_days", String(v.precip_days ?? 2), [["1", "하루(오늘 00시~)"], ["2", "이틀(전일 00시~)"], ["3", "3일(그제 00시~)"], ["0", "직접 입력"]], 170, "강수 기간 빠른 설정"))
          + (BJ ? OPT.warn(W.basis) : OPT.hint("지금 이 PC 는 스방에 닿지 않아 기상청 AWS 로 들어갑니다(행망에서는 스방)."))
          + `<div class="ogrp-src">${OPT.radio("precip_src", v.precip_src || "aws", [["aws", "AWS 기준 강수량", "기상청 대표지점"], ["avg", "평균강수량", "스마트 통합 방재시스템"], ["both", "둘 다 병기", "HWP 는 평균값"]])}</div>`);
      }
      h += OPT.fold("다우지점", "daw",
        `<div class="ogrp-daw">${OPT.radio("daw_src", v.daw_src || "kma", [["kma", "기상청 AWS 만", "경남 53개소"], ["bangjae", "스방 데이터", "265개소"]]) + (BJ ? OPT.warn(W.daw) : "")}`
        + OPT.line(OPT.txt("시군당"), OPT.inp("daw_per_sigun", v.daw_per_sigun ?? 2, { type: "number", w: 64, min: 1, label: "시군당 다우지점 수" }), OPT.txt("개, 전체"), OPT.inp("daw_total", v.daw_total ?? 10, { type: "number", w: 64, min: 1, label: "전체 다우지점 수" }), OPT.txt("개소까지")) + `</div>`
        + `<div class="msg ok" id="o-rrb" hidden>↑ 강수량 자료가 스방이라 스방 화면의 다우지점 3곳이 들어갑니다</div>`);
      h += OPT.fold("특보 해제 표시", "end",
        `<div class="rads">${OPT.radio("alert_end", v.alert_end || "plain", [["plain", "지금처럼", "해제 15일 밤(21~24) — 시각만 작게"], ["sup", "해제 일시 전체 위첨자", "해제 15일 밤(21~24) 전체를 작게 위로"], ["ruby", "덧말", "해역 · 시군 글 위(아래)에 — 해제 시각이 같으면 한 번, 다르면 줄마다"]])}</div>`
        + OPT.line(OPT.txt("덧말 자리"), `<div class="rads">${OPT.radio("alert_end_below", String(v.alert_end_below) === "1" || v.alert_end_below === true ? "1" : "0", [["0", "위"], ["1", "아래"]])}</div>`));
      h += OPT.fold("특보 지역 축약", "cmp",
        OPT.line(`<button type="button" class="sw2" role="switch" data-k="hwp_alert_compact" aria-checked="${!!v.hwp_alert_compact}" aria-label="특보 지역 축약"></button>`,
          OPT.txt("제외"), OPT.inp("hwp_alert_compact_threshold", v.hwp_alert_compact_threshold ?? 5, { type: "number", w: 60, min: 0, label: "제외 개수" }), OPT.txt("개 이하면 '전 시군(제외:…)'")));
      if (강수) {                                        // 웹(서버판)도 — 고르기 창은 서버에 받아 둔 · 올린 파일로(server/src/dailyweb.rs)
        const pick = id => `<div class="row2 oline"><button type="button" class="btn sm" data-dpick>고르기 · 미리보기</button><span class="otxt" id="${id}"></span></div>`;
        h += OPT.fold("1쪽 소방", "p1", pick("p1-name"));
        h += OPT.fold("2쪽", "p2",
          OPT.line(OPT.txt("① NDMS 훈련"), OPT.inp("p2_ndms_kind", v.p2_ndms_kind || "한파", { w: 90, label: "훈련 종류" }),
            OPT.inp("p2_ndms_time", v.p2_ndms_time || "11:00", { type: "time", w: 110, label: "훈련 시각" }),
            OPT.inp("p2_ndms_sigun", v.p2_ndms_sigun || "", { w: 150, ph: "비우면 요일 차례", label: "훈련 시군" }))
          + OPT.line(OPT.txt("② 기타"), OPT.inp("p2_etc", v.p2_etc || "", { w: 340, ph: "예) 도로 결빙 관련 교통안전 모니터링 철저 …", label: "기타 조치사항" }))
          + OPT.line(OPT.txt("③④ 행안부"), pick("p2-name")));
      }
      if (task === "weather" && d.wait1700)
        h += OPT.fold("17시 대기", "w17", OPT.sw("wait_1700", !!v.wait_1700, "17시 발표 자료를 기다린 뒤 작성", "최대 60분, 1분마다 확인"));
      el.innerHTML = h;
      /* 1쪽 소방 · ③④ 행안부 — 고르기 창(app.js dailyDlg). 고른 파일 이름만 보인다 */
      const nm = x => x && !x.startsWith("skip:") ? x.split(/[\\/]/).pop() : x ? "소방 없이(견본 그대로)" : "고른 파일 없음 — 만들 때 그날 파일을 찾거나 받습니다";
      const names = () => { const a = el.querySelector("#p1-name"), b = el.querySelector("#p2-name"); if (a) a.textContent = nm(v.p1_fire); if (b) b.textContent = nm(v.p2_mois); };
      names();
      el.querySelectorAll("[data-dpick]").forEach(b => b.addEventListener("click", async () => {
        if (!window.dailyPick) return;
        await window.dailyPick();
        try { const r = await API.p("opt_daily", "읽기", []); if (r?.ok) Object.assign(v, r.v?.v || {}); } catch { }
        names(); sum();
        window.MG?.live?.(false);                          // 고른 소방 · 행안부로 오른쪽 실시간 다시
      }));
      const md = x => { const m = String(x || "").match(/^\d{4}-(\d{2})-(\d{2})[ T](\d{2})/); return m ? `${+m[1]}.${+m[2]} ${m[3]}시` : ""; };
      const sum = () => {                                 // 접힌 줄에 지금 고른 것
        const o = OPT.read(el), put = (id, t) => { const e = el.querySelector(`[data-sum="${id}"]`); if (e) e.textContent = t; };
        put("wx", o[wk] === "text" ? "글자" : `아이콘 · ${o.wicon_mm || 8}mm`);
        const bang = 강수 && o.daily_rain_src === "bangjae";
        if (강수) put("rain", o.do_precip === false ? "넣지 않음" : `${bang ? "스방" : "기상청 AWS"} · ${md(el.querySelector('[data-k="precip_start"]')?.value)} ~ ${md(OPT.ymdh(OPT.base6()))}`);
        put("daw", bang ? "스방 화면 3곳" : `${o.daw_src === "bangjae" ? "스방 데이터" : "기상청 AWS"} · 시군당 ${o.daw_per_sigun} · 전체 ${o.daw_total}곳`);
        put("end", o.alert_end === "sup" ? "해제 일시 위첨자" : o.alert_end === "ruby" ? `덧말 · ${o.alert_end_below === "1" || o.alert_end_below === true ? "아래" : "위"}` : "지금처럼");
        put("cmp", o.hwp_alert_compact ? `켬 · ${o.hwp_alert_compact_threshold}개 이하` : "끔");
        put("p1", el.querySelector("#p1-name")?.textContent || "");
        put("p2", `NDMS ${o.p2_ndms_kind || ""} ${o.p2_ndms_time || ""}`);
        put("w17", o.wait_1700 ? "켬" : "끔");
      };
      const sync = () => {                                // 강우/강풍 보고서 기준이면 출처 · 다우지점 고르기를 흐리게(옛 _보고서따라)
        if (강수) {
          const on = OPT.val(el, "daily_rain_src") === "bangjae" && BJ;
          OPT.dim([...el.querySelectorAll(".ogrp-src input, .ogrp-daw input")], on);
          el.querySelector("#o-rrb").hidden = !on;
        }
        sum();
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
