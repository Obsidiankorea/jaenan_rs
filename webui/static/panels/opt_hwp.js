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
      // 간단히(사용자 2026-12-14) — 체크박스 한 줄씩. 일일상황보고 날씨 칸은 늘 아이콘으로 시작(글자는 그때그때 고른다)
      const 글자 = task === "daily" ? false : v[wk] === "text";
      const endSel = v.alert_end === "ruby" ? (String(v.alert_end_below) === "1" || v.alert_end_below === true ? "ruby_below" : "ruby") : (v.alert_end || "ruby");
      let h = `<section class="card2 otop ochks">`
        + OPT.chk(pk, v[pk] !== false, "예비특보 포함", { title: "특보 줄 아래에 같은 꼴로 — 예) <호우예비특보2개시군> 김해, 양산 예상 8/16 오후" })
        + OPT.chk(wk, 글자, "날씨 칸 글자로", { onv: "text", offv: "icon", title: "기본은 아이콘 — 켜면 시군 집계 글자(예: 맑음10,구름많음8)", tail: `<span class="otxt">아이콘</span>${OPT.inp("wicon_mm", v.wicon_mm ?? 8, { type: "number", w: 52, min: 3, max: 30, label: "아이콘 높이(mm)" })}<span class="otxt">mm</span>` })
        + (task === "weather" ? OPT.chk("prc_days", v.prc_days === true || v.prc_days === "1", "날짜 칸에 예상 강수량", { title: "켜면 동네예보 통보문 1 · 2 · 3 칸 글 아래에 '* 예상 강수량' 줄도 넣는다 — 기본은 끔" }) : "")
        + OPT.chk("hwp_alert_compact", !!v.hwp_alert_compact, "특보 지역 축약", { title: "제외가 그 수 이하면 '전 시군(제외:…)'", tail: `${OPT.inp("hwp_alert_compact_threshold", v.hwp_alert_compact_threshold ?? 5, { type: "number", w: 52, min: 0, label: "제외 개수" })}<span class="otxt">개 이하 제외</span>` })
        + `<label class="ochk"><span>특보 해제 표시</span>${OPT.sel("alert_end", endSel, [["plain", "지금처럼(시각만 작게)"], ["sup", "해제 일시 전체 위첨자"], ["ruby", "덧말 — 위"], ["ruby_below", "덧말 — 아래"]], 190, "특보 해제 표시")}</label>`
        + `</section>`;
      // 날짜가 박힌 칸(기간 시작 · 훈련 시군)은 적은 그날 것만 보인다 — 어제 것이 오늘 보고에 나가지 않게(숨은 칸에 보고일을 함께 저장)
      const 보고일 = (typeof dailyT === "function" ? dailyT() : OPT.ymdh(OPT.base6()).replace(/\D/g, "")).slice(0, 8);
      const 시작 = n => OPT.daysStart(n, false, new Date(+보고일.slice(0, 4), +보고일.slice(4, 6) - 1, +보고일.slice(6, 8)));   // 새벽(0~3시)에 열면 보고일은 어제다 — 그날에서 센다
      const 날칸 = k => `<input type="hidden" data-k="${k}" value="${보고일}">`;
      if (강수) {
        if (v.precip_day !== 보고일) { v.precip_start = ""; if (String(v.precip_days) === "0") v.precip_days = 2; }   // 직접 적은 시작은 그날만, 다음 날은 기본(이틀)
        const 기본시작 = 시작(2);
        h += OPT.fold("강수량", "rain",
          OPT.sw("do_precip", v.do_precip !== false, "강수량 입력")
          + OPT.line(OPT.txt("자료"), `<div class="rads">${OPT.radio("daily_rain_src", v.daily_rain_src || (v.rain_report_basis === false ? "kma" : "bangjae"), [["bangjae", "스방"], ["kma", "기상청 AWS"]])}</div>`)
          + OPT.line(OPT.txt("기간 시작"), OPT.dt("precip_start", v.precip_start || 기본시작, { hh: true, label: "기간 시작" }), 날칸("precip_day"), OPT.txt(`~ ${OPT.ymdh(OPT.base6())}시`))
          + OPT.line(OPT.txt("빠른 설정"), OPT.sel("precip_days", String(v.precip_days ?? 2), [["1", "하루(오늘 00시~)"], ["2", "이틀(전일 00시~)"], ["3", "3일(그제 00시~)"], ["0", "직접 입력"]], 170, "강수 기간 빠른 설정"))
          + (BJ ? OPT.warn(W.basis) : OPT.hint("지금 이 PC 는 스방에 닿지 않아 기상청 AWS 로 들어갑니다(행망에서는 스방)."))
          + `<div class="ogrp-src">${OPT.radio("precip_src", v.precip_src || "aws", [["aws", "AWS 기준 강수량", "기상청 대표지점"], ["avg", "평균강수량", "스마트 통합 방재시스템"], ["both", "둘 다 병기", "HWP 는 평균값"]])}</div>`);
      }
      h += OPT.fold("다우지점", "daw",
        `<div class="ogrp-daw">${OPT.radio("daw_src", v.daw_src || "kma", [["kma", "기상청 AWS 만", "경남 53개소"], ["bangjae", "스방 데이터", "265개소"]]) + (BJ ? OPT.warn(W.daw) : "")}`
        + OPT.line(OPT.txt("시군당"), OPT.inp("daw_per_sigun", v.daw_per_sigun ?? 2, { type: "number", w: 64, min: 1, label: "시군당 다우지점 수" }), OPT.txt("개, 전체"), OPT.inp("daw_total", v.daw_total ?? 10, { type: "number", w: 64, min: 1, label: "전체 다우지점 수" }), OPT.txt("개소까지")) + `</div>`
        + `<div class="msg ok" id="o-rrb" hidden>↑ 강수량 자료가 스방이라 스방 화면의 다우지점 3곳이 들어갑니다</div>`);
      if (강수) {                                        // 웹(서버판)도 — 고르기 창은 서버에 받아 둔 · 올린 파일로(server/src/dailyweb.rs)
        const pick = id => `<div class="row2 oline"><button type="button" class="btn sm" data-dpick>고르기 · 미리보기</button><span class="otxt" id="${id}"></span></div>`;
        h += OPT.fold("1쪽 소방", "p1", pick("p1-name"));
        h += OPT.fold("2쪽", "p2",
          OPT.line(OPT.txt("① NDMS 훈련"), OPT.inp("p2_ndms_kind", v.p2_ndms_kind || "한파", { w: 90, label: "훈련 종류" }),
            OPT.inp("p2_ndms_time", v.p2_ndms_time || "11:00", { type: "time", w: 110, label: "훈련 시각" }),
            OPT.inp("p2_ndms_sigun", v.p2_ndms_day === 보고일 ? v.p2_ndms_sigun || "" : "", { w: 180, ph: "오늘만 · 비우면 요일 차례", label: "훈련 시군" }), 날칸("p2_ndms_day"))
          + OPT.line(OPT.txt("② 기타"), OPT.inp("p2_etc", v.p2_etc || "", { w: 340, ph: "예) 도로 결빙 관련 교통안전 모니터링 철저 …", label: "기타 조치사항" }))
          + OPT.line(OPT.txt("③④ 행안부"), pick("p2-name")));
      }
      if (task === "weather" && d.wait1700)
        h += OPT.fold("17시 대기", "w17", OPT.sw("wait_1700", !!v.wait_1700, "17시 발표 자료를 기다린 뒤 작성", "최대 60분, 1분마다 확인"));
      el.innerHTML = h;
      /* 1쪽 소방 · ③④ 행안부 — 고르기 창(app.js dailyDlg). 고른 파일 이름만 보인다 */
      const nm = x => x && !x.startsWith("skip:") ? x.split(/[\\/]/).pop() : x ? "소방 없이(서식 예시 — 빨간 글씨)" : "고른 파일 없음 — 만들 때 그날 파일을 찾거나 받습니다";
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
        const bang = 강수 && o.daily_rain_src === "bangjae";
        if (강수) put("rain", o.do_precip === false ? "넣지 않음" : `${bang ? "스방" : "기상청 AWS"} · ${md(el.querySelector('[data-k="precip_start"]')?.value)} ~ ${md(OPT.ymdh(OPT.base6()))}`);
        put("daw", bang ? "스방 화면 3곳" : `${o.daw_src === "bangjae" ? "스방 데이터" : "기상청 AWS"} · 시군당 ${o.daw_per_sigun} · 전체 ${o.daw_total}곳`);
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
          if (dd !== lastDays) { lastDays = dd; if (dd !== "0") OPT.set(el, "precip_start", 시작(dd)); }
        }
        sync();
      });
      if (강수 && lastDays !== "0") OPT.set(el, "precip_start", 시작(lastDays));   // 열 때 다시 계산(날짜가 굳지 않게)
      sync();
      return { save: () => call("저장", OPT.read(el)) };
    };
  }
  PANELS.opt_weather = { title: "기상상황보고 옵션", render: hwpRender("weather") };
  PANELS.opt_daily = { title: "일일상황보고 옵션", render: hwpRender("daily") };
})();
