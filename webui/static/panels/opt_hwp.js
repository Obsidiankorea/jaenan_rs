"use strict";
/* 기상상황보고 · 일일상황보고 옵션 서랍 — 옛 ⚙(plugins/_hwp_options.py)의 칸 전부 + 기상상황보고 줄 옆 [17시 대기].
   기상상황보고 서식에는 강수량 칸이 없어 강수량 묶음은 일일상황보고에만(옛 창과 같다). */
(() => {
  function hwpRender(task) {
    return async (el, call) => {
      const d = await call("읽기"), v = d.v, 강수 = task === "daily", W = d.warn || {};
      const wk = `wicon_${task}`;
      let h = OPT.card("문서", "", OPT.radio("hwp_open_mode", v.hwp_open_mode || "new", [["new", "새 문서 열기", "서식에서 생성"], ["existing", "기존(열려있는) 문서 수정"]]));
      h += OPT.card("날씨 칸", "+1w1 ~ +10w",
        OPT.radio(wk, v[wk] || "text", [["text", "글자로 전부", "예: 맑음10,구름많음8"], ["icon", "아이콘 하나", "시군이 가장 많은 날씨 · 같으면 더 흐리거나 비 오는 쪽"]])
        + OPT.line(OPT.txt("아이콘 높이"), OPT.inp("wicon_mm", v.wicon_mm ?? 8, { type: "number", w: 64, min: 3, max: 30, label: "아이콘 높이(mm)" }), OPT.txt("mm"))
        + OPT.hint("가끔 비·한때 비는 한 아이콘으로 묶어 셉니다 · 칸 끝 2(밤)의 맑음·구름많음은 밤 그림"));
      if (!강수) h += OPT.card("강수량", "", OPT.hint("기상상황보고 서식에는 강수량 칸이 없어 강수량은 조회하지 않습니다."));
      else {
        const 기본시작 = OPT.daysStart(2);
        h += OPT.card("강수량", "[1강]~[18강]",
          OPT.sw("do_precip", v.do_precip !== false, "강수량 입력")
          + OPT.line(OPT.txt("기간 시작"), OPT.inp("precip_start", v.precip_start || 기본시작, { w: 150, ph: "YYYY-MM-DD HH", label: "기간 시작" }), OPT.txt(`~ ${OPT.ymdh(OPT.base())}시(기준 일시)`))
          + OPT.line(OPT.txt("빠른 설정"), OPT.sel("precip_days", String(v.precip_days ?? 2), [["1", "하루(오늘 00시~)"], ["2", "이틀(전일 00시~)"], ["3", "3일(그제 00시~)"], ["0", "직접 입력"]], 170, "강수 기간 빠른 설정"))
          + OPT.hint("비우면 전일 00시부터. 끝은 왼쪽 위 기준 일시입니다. 빠른 설정을 고르면 열 때마다 그 날수로 다시 계산합니다.")
          + (!BJ ? "" : OPT.sw("rain_report_basis", !!v.rain_report_basis, "강우/강풍 보고서 기준", "스방 [보고서 › 강우/강풍] 화면 그대로 — 강수량 = 시·군별 강우량 현황의 기간누적, 다우지점 = 화면 위 '다우지점 순위' 3곳(고정). 기상청 값은 쓰지 않고, 기상청 지점인데 스방 값이 다르면 끝나고 알려 줍니다. 기간 시작은 날짜만 씁니다. [06시] 작업에도 적용.")
          + OPT.warn(W.basis)
          + `<div class="ogrp-src">${OPT.radio("precip_src", v.precip_src || "aws", [["aws", "AWS 기준 강수량", "기상청 대표지점"], ["avg", "평균강수량", "스마트 통합 방재시스템"], ["both", "둘 다 병기", "HWP 서식은 칸이 하나라 평균값으로 들어갑니다(병기는 카톡보고에서만 나뉨)"]])}</div>`
          + OPT.hint("관측망이 달라 값이 다릅니다.")));
      }
      h += OPT.card("다우지점", "[다우지점] 필드",
        `<div class="ogrp-daw">${BJ ? OPT.radio("daw_src", v.daw_src || "kma", [["kma", "기상청 AWS 만", "경남 53개소 · 기존 방식"], ["bangjae", "스방 데이터", "265개소 · AWS 없는 지점까지"]]) + OPT.warn(W.daw) : ""}`
        + OPT.line(OPT.txt("시군당"), OPT.inp("daw_per_sigun", v.daw_per_sigun ?? 2, { type: "number", w: 64, min: 1, label: "시군당 다우지점 수" }), OPT.txt("개, 전체"), OPT.inp("daw_total", v.daw_total ?? 10, { type: "number", w: 64, min: 1, label: "전체 다우지점 수" }), OPT.txt("개소까지")) + `</div>`
        + `<div class="msg ok" id="o-rrb" hidden>↑ 강우/강풍 보고서 기준이 켜져 있어 스방 화면의 다우지점 3곳이 들어갑니다</div>`
        + (BJ ? OPT.hint("스방은 하루씩 나눠 받아 합산하므로 기간이 길면 몇 초 더 걸립니다.") : ""));
      if (강수 && window.API?.pick_file) h += OPT.card("2쪽 — 재난안전 예방활동 등", "[예방활동] 칸",
        OPT.sw("p2_on", v.p2_on !== false, "2쪽 만들기", "끄면 2쪽을 지웁니다. 글꼴은 전부 휴먼명조 13pt")
        + OPT.line(OPT.txt("① NDMS 훈련"), OPT.inp("p2_ndms_kind", v.p2_ndms_kind || "한파", { w: 90, label: "훈련 종류" }),
          OPT.inp("p2_ndms_time", v.p2_ndms_time || "11:00", { w: 64, label: "훈련 시각" }),
          OPT.inp("p2_ndms_sigun", v.p2_ndms_sigun || "", { w: 170, ph: "비우면 요일 차례", label: "훈련 시군" }))
        + OPT.hint("날짜는 보고일 전날 · 시군은 요일 차례(월 창원·진주·통영 … 금 남해·하동·산청, 주말은 훈련 줄 없음) · PS-LTE 점검 줄은 고정")
        + OPT.line(OPT.txt("② 기타 조치사항"), OPT.inp("p2_etc", v.p2_etc || "", { w: 430, ph: "예) 도로 결빙 관련 교통안전 모니터링 철저 …", label: "기타 조치사항" }))
        + `<div class="row2 oline"><span class="otxt">③④ 행안부 일일상황</span><button type="button" class="btn sm" id="p2-pick">파일 고르기</button><span class="otxt" id="p2-name"></span>
           <input type="hidden" data-k="p2_mois" value="${esc(v.p2_mois || "")}"></div>
           <div id="p2-list"></div>`
        + OPT.hint("행안부 「국민 안전관리 일일상황(06시)」 hwpx 를 고르면 대처상황 묶음(구제역 · ASF · AI · 대설 …)과 주요 사고가 보입니다. 넣을 것만 켜 두세요 — ○ 를 떼고 날짜에 요일을 붙여 우리 꼴로 옮깁니다(< > 표는 뺌)."));
      h += OPT.card("특보 지역 축약", "",
        OPT.line(`<button type="button" class="sw2" role="switch" data-k="hwp_alert_compact" aria-checked="${!!v.hwp_alert_compact}" aria-label="특보 지역 축약"></button>`,
          OPT.txt("제외"), OPT.inp("hwp_alert_compact_threshold", v.hwp_alert_compact_threshold ?? 5, { type: "number", w: 60, min: 0, label: "제외 개수" }), OPT.txt("개 이하면 '전 시군(제외:…)'")));
      h += OPT.card("예비특보", "[특보] 칸",
        OPT.sw(`alert_pre_${task}`, !!v[`alert_pre_${task}`], "예비특보 포함", "특보와 같은 꼴로 특보 줄 아래에 — 예) <호우예비특보2개시군> 김해, 양산 예상 8/16 오후(12~18시). 발표된 특보가 없으면 '기상특보 없음' 다음 줄에. 끄면 예비특보는 넣지 않습니다."));
      if (task === "weather" && d.wait1700)
        h += OPT.card("17시 대기", "줄 옆 단추", OPT.sw("wait_1700", !!v.wait_1700, "17시 발표 자료를 기다린 뒤 작성", "최대 60분, 1분마다 확인 — 끄면 기다리지 않는다"));
      el.innerHTML = h;
      /* 2쪽 — 행안부 파일의 묶음 · 사고를 켜고 끄는 목록(data-multi = p2_pick_b · p2_pick_a 로 저장). 저장된 목록이 없으면 다 켠다 */
      const p2list = async (path, keep) => {
        const box = el.querySelector("#p2-list"), nm = el.querySelector("#p2-name");
        if (!box) return;
        box.innerHTML = ""; nm.textContent = path ? "읽는 중…" : "고른 파일 없음";
        if (!path) return;
        let m; try { m = await call("행안부", path); } catch (e) { nm.textContent = "⚠ 읽지 못함 — " + (e?.message || e); return; }
        if (!m?.blocks) { nm.textContent = "⚠ 읽지 못함"; return; }
        nm.textContent = m.name;
        const on = (k, t) => !keep || !Array.isArray(v[k]) || v[k].includes(t);
        const strip = t => t.replace(/^○\s*/, "");
        const grp = (k, 제목, xs) => !xs.length ? `<div class="hint">${esc(제목)} — 없음</div>` :
          `<div class="otxt" style="margin:6px 0 2px"><b>${esc(제목)}</b></div><div class="tg" data-k="${k}" data-multi="1" style="display:flex;flex-direction:column;align-items:stretch;gap:4px">${xs.map(x => {
            const o = on(k, x.title);
            return `<span data-v="${esc(x.title)}" class="${o ? "on" : ""}" role="checkbox" aria-checked="${o}" tabindex="0" style="text-align:left;white-space:normal" title="${esc(x.lines.join("\n"))}">${esc(strip(x.title))}</span>`;
          }).join("")}</div>`;
        box.innerHTML = grp("p2_pick_b", "③ 대처상황(묶음마다 번호가 붙습니다)", m.blocks) + grp("p2_pick_a", "④ 국내 주요 사고", m.accidents);
      };
      el.querySelector("#p2-pick")?.addEventListener("click", async () => {
        const f = await API.pick_file("", ["한글 (*.hwpx;*.hwp)", "모든 파일 (*.*)"]);
        if (!f) return;
        el.querySelector('[data-k="p2_mois"]').value = f;
        p2list(f, false);
      });
      if (강수) p2list(v.p2_mois || "", true);
      const sync = () => {                                // 강우/강풍 보고서 기준이면 출처 · 다우지점 고르기를 흐리게(옛 _보고서따라)
        if (강수) {
          const on = OPT.val(el, "rain_report_basis");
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
