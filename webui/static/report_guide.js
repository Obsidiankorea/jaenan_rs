"use strict";
/* 보고서 작성 도우미 — 왼쪽 옵션을 보고서 차례(구역)대로 묶고, 오른쪽에 그 보고서의 실제 완성본 쪽을 다 펼친다.
   - 상황판단회의(meeting)는 손으로 만든 구역 표(아래 Z — 자료 · 개념 · 지금 값 · 바뀜까지).
   - 그 밖의 보고서는 guide/<카드>/guide.json — 완성본에서 □ 소제목 · 작성법 메모를 자동으로 뽑은 것(tools/guide/make.sh). 손볼 때는 그 JSON 을 고친다.
   - 펼친 구역 하나만 내용이 보이고 나머지는 제목 줄만(접힘).
   - 왼쪽 구역을 고르면(누르기 · 포커스 · 잠깐 올려 두기) 오른쪽 그 자리가 강조되고 그리로 굴러간다. 오른쪽 자리를 누르면 왼쪽 그 구역으로.
   - 구역마다: 무엇을 참고하나(자료) · 지금 값(실시간) · 원본 작성법 메모 · 개념(i) · 위키 · 이 옵션이면 오른쪽이 어떻게 바뀌나(state).
   - 오른쪽: 확대(− 맞춤 +, Ctrl+휠) · 구역 크게 보기(⤢ · 두 번 누르기).
   - Z[].live(o) 는 나중에 견본 그림 대신 그 자리에 실제로 들어갈 그림을 끼울 자리 — 지금은 비어 있다(강조 · 딱지 · 빠짐 무늬만).
   견본 쪽 그림 = static/guide/meeting/p*.jpg (원본 hwpx 를 rhwp 로 그린 것, 2026-11-30). 구역 상자는 쪽 비율(0~1). */
(() => {
  const PAGES = [
    { src: "guide/meeting/p1.jpg", ar: 0.7071 },
    { src: "guide/meeting/p1b.svg", ar: 2.2143 },   // 원본에 없던 강우 현황 · 순간최대 풍속 — 가상 값으로 그린 작은 쪽(2026-12)
    { src: "guide/meeting/p2.jpg", ar: 0.7071 },
    { src: "guide/meeting/p3.jpg", ar: 0.7071 },
    { src: "guide/meeting/p4.jpg", ar: 0.7071 },
    { src: "guide/meeting/p5.jpg", ar: 1.4142 },
  ];
  const WATER = ["호우", "태풍", "풍랑"];
  const kinds = () => [...document.querySelectorAll("#o-kinds .on")].map(x => x.dataset.v);
  const val = k => $(`o-${k}`)?.value?.trim() || "";
  const md = s => { const d = new Date(s); return isNaN(d) ? "" : `${d.getMonth() + 1}.${d.getDate()}.`; };
  const WD = "일월화수목금토";

  /* 달 나이(일, 0 = 삭) — reports/src/tide.rs moon_age 와 같다(2000-01-07 03:14 KST 삭, 삭망월 29.530588853일) */
  const moonAge = t => { const d = (t - new Date(2000, 0, 7, 3, 14)) / 864e5, m = 29.530588853; return ((d % m) + m) % m; };
  function spring(t) {                       // 대조기(계산) — 삭 · 망 뒤 −1~+3일. 그 안이면 [시작, 끝]
    const age = moonAge(t);
    for (const syz of [0, 14.765294, 29.530588853]) {
      const off = age - syz;
      if (off >= -1 && off <= 3) { const s = new Date(t - off * 864e5); return [new Date(s - 864e5), new Date(+s + 3 * 864e5)]; }
    }
    return null;
  }
  function nextSpring(t) { for (let i = 1; i <= 16; i++) { const d = new Date(+t + i * 864e5), s = spring(d); if (s) return s; } return null; }
  const baseDate = () => { const e = val("end"); return e ? new Date(e) : (() => { const v = $("dt")?.value; return v ? new Date(v) : new Date(); })(); };

  /* ── 하천 주요지점별 수위 — 보고서 표와 같은 지점 · 값(API river_now = 지도 서버 /api/river → nature::river_rows).
     구역을 펼치면 받고(5분 지나면 다시), 오면 표를 다시 그린다 */
  const RV = { d: null, at: 0, busy: false }, RV_ST = ["정상", "관심", "주의", "경계", "심각"];
  const RV_META = { 성하리: ["낙동강", "대구"], 적포교: ["낙동강", "합천"], 남포동: ["낙동강", "밀양"], 삼랑진교: ["낙동강", "밀양"], 소랑교: ["낙동강", "함안"],
    덕오리: ["남강", "진주"], 대사교: ["남강", "함안"], 황강교: ["황강", "합천"], 일중리: ["섬진강", "임실"], 읍내리: ["섬진강", "하동"] };
  function riverLoad(force) {
    if (RV.busy || (!force && RV.d && Date.now() - RV.at < 300000)) return;
    RV.busy = true; later();
    Promise.resolve().then(() => API.river_now()).catch(e => ({ ok: false, err: e.message || String(e) }))
      .then(d => { RV.d = d || { ok: false, err: "답이 없습니다" }; RV.at = Date.now(); }).finally(() => { RV.busy = false; MG.refresh(); });
  }
  function riverLive() {
    if (MG.cur === "river") riverLoad();
    const d = RV.d, again = `<button class="btn sm" type="button" data-rvre>다시 받기</button>`;
    if (!d) return `<span class="mgk">수위 받는 중…</span>`;
    if (!d.ok) return `<span class="mgk warn">수위를 못 받았습니다 — ${esc(d.err || "")}</span> ${again}`;
    const rows = d.rows, f = v => v == null ? "-" : Number(v).toFixed(2);
    const groups = []; for (const r of rows) { const g = RV_META[r.name]?.[0] || ""; if (groups.at(-1)?.[0] === g) groups.at(-1)[1]++; else groups.push([g, 1]); }
    const thr = (i, lv, n) => `<tr><th class="lv${lv}">${n}</th>${rows.map(r => `<td>${f(r.thr?.[i])}</td>`).join("")}</tr>`;
    const late = rows.filter(r => r.late).map(r => r.name);
    return `<div class="rvwrap"><table class="mgt rvt"><tr><th rowspan="3">구분</th>${groups.map(([g, n]) => `<th colspan="${n}">${esc(g)}</th>`).join("")}</tr>
        <tr>${rows.map(r => `<th>${esc(RV_META[r.name]?.[1] || "")}</th>`).join("")}</tr><tr>${rows.map(r => `<th>${esc(r.name)}</th>`).join("")}</tr>
        ${thr(3, 4, "심각")}${thr(2, 3, "경계")}${thr(1, 2, "주의")}${thr(0, 1, "관심")}
        <tr class="rvnow"><th>현수위</th>${rows.map(r => `<td class="lv${Math.max(0, RV_ST.indexOf(r.st))}">${f(r.v)}</td>`).join("")}</tr>
        <tr><th>상태</th>${rows.map(r => `<td class="lv${Math.max(0, RV_ST.indexOf(r.st))}">${esc(r.st || "-")}</td>`).join("")}</tr></table></div>
      <small class="hint">홍수통제소 실시간 수위(m) · ${esc(d.at || "")} 받음${late.length ? ` · 90분 넘게 늦은 지점은 「-」: ${late.map(esc).join(", ")}` : ""} · 보고서는 만들 때 다시 받습니다.</small> ${again}`;
  }
  document.addEventListener("click", e => { if (e.target.closest("[data-rvre]")) riverLoad(true); });

  /* ── 구역 — 보고서 차례대로. box = [x0, y0, x1, y1] (쪽 비율) */
  const Z = [
    { id: "head", n: "표지", t: "제목 · 기간", p: 0, box: [.09, .045, .91, .108], fields: ["kinds", "title", "start", "end"],
      src: ["고른 재난 종류", "기간 끝 → 날짜 · 요일 · 시각"],
      info: `<p>맨 위 제목 상자는 <b>「기간 + 재난 종류 + 대비 상황판단회의」</b>, 그 아래 줄은 회의 날짜 · 시각입니다. 제목을 비우면 기간과 고른 종류로 만듭니다(예: 「7.18.~19. 호우 대비」).</p>
        <p>기간은 특보 이력을 훑는 범위이기도 합니다 — 시작을 비우면 전일 00시, 끝을 비우면 지금입니다.</p>`,
      state(o) { const t = val("title"); return { tag: t ? `「${t}」` : "비우면 「기간 종류 대비」" }; } },

    { id: "alert", n: "Ⅰ", t: "기상특보", p: 0, box: [.09, .113, .9, .28],
      src: ["기상청 API허브 특보 현황(wrn_now_data)", "기간 중 특보 이력"],
      memo: "[기상청 홈페이지] 기상특보현황 또는 [스마트통합방재시스템] 강우현황 및 대처상황보고의 기상특보 데이터",
      wiki: ["기상특보", "호우특보", "예비특보"], q: "특보",
      info: `<p><b>주의보 · 경보</b> — 기상청이 재해가 날 만한 현상이 예상될 때 냅니다. 호우는 <b>3시간 60mm 이상 또는 12시간 110mm 이상</b>이 예상되면 주의보, <b>3시간 90mm 또는 12시간 180mm 이상</b>이면 경보입니다.</p>
        <p><b>예비특보</b>는 특보를 낼 가능성이 높을 때 미리 알리는 것으로, 발효 시각 대신 <b>시간대</b>(새벽 00~06시 등)를 씁니다 — 원본 표의 「7.19. 00시~06시」가 그것입니다.</p>
        <p>보고서에는 기간 중 특보 이력의 <b>첫 줄</b>이 표로 들어가고, 없으면 「기간 중 … 특보 없음」 한 줄이 됩니다.</p>`,
      live() {
        const xs = (S.alerts || []);
        if (!xs.length) return `<span class="mgk">지금(기준 일시) 경남 발효 특보 없음</span>`;
        return xs.slice(0, 6).map(a => `<span class="mgk" style="--c:${AL_C[alParse(a.name).t] || "#94a3b8"}"><i></i><b>${esc(a.name)}</b> ${esc(a.regions.slice(0, 4).join("·"))}${a.regions.length > 4 ? ` 외 ${a.regions.length - 4}` : ""}</span>`).join("");
      },
      state() { return { tag: (S.alerts || []).length ? `지금 ${S.alerts.length}건 발효` : "지금 특보 없음 → '특보 없음' 한 줄" }; } },

    { id: "outlook", n: "Ⅰ", t: "기상전망 · 예상강수량", p: 0, box: [.09, .285, .91, .54],
      src: ["부산지방기상청 육상예보 통보문 — (종합) · 날짜별 전망", "통보문의 예상강수량 줄"],
      wiki: ["기상통보문", "통보문"], q: "통보문",
      info: `<p><b>통보문</b>은 지방기상청이 하루 여러 번 내는 글 예보입니다. 「(종합)」 한 줄 + 날짜 묶음별 전망 + 「※ 예상강수량」 줄로 되어 있고, 보고서는 이것을 그대로 옮깁니다.</p>
        <p>윗첨자로 붙은 <b>(00~06시)</b> 같은 시간대는 원본처럼 작게 들어갑니다. 넷째 묶음부터는 셋째 아래 줄로 이어 붙입니다.</p>` },

    { id: "rain3h", n: "Ⅰ", t: "시간대별 예상 강우량", p: 0, box: [.09, .548, .905, .96],
      src: ["기상청 단기예보 격자 — 3시간 강수량 분포도 16칸"],
      memo: "방재기상플랫폼-예특보-예보-단기예보-분포도(단기)-강수형태, 부산경남, 150px고정 후 필요에 따라 3시간 간격 선택",
      info: `<p>단기예보의 3시간 강수량 격자를 칸마다 한 장씩, <b>16칸(48시간)</b> 그립니다. 기준 시각 앞 칸은 비워 원본처럼 시각이 맞게 줄을 세웁니다.</p>
        <p>색이 진할수록(초록 → 파랑 → 보라 → 빨강) 많이 옵니다. 범례 단위는 mm/3h 입니다 — 3시간 60mm 이상이 이어지면 호우주의보 기준에 닿습니다.</p>` },

    { id: "map3h", n: "Ⅰ", t: "3시간 분포도 (맨 뒤 가로 쪽)", p: 5, box: [.06, .06, .93, .94],
      src: ["단기예보 강수형태 분포도(부산경남)"],
      info: `<p>원본 끝에 붙은 가로 쪽 — 같은 3시간 분포도를 크게 놓은 것입니다. 서식에 이미 들어 있어 따로 고를 것은 없습니다.</p>` },

    { id: "rainwind", n: "Ⅰ", t: "강우 현황 · 순간최대 풍속", p: 1, box: [.04, .05, .96, .95], fields: ["rain_src"],
      src: ["강우 — 기상청 AWS 시군 대표 지점 기간누적 또는 스방 [보고서 › 강우/강풍] 기간누적(옵션)", "풍속 — 기상청 AWS 일 순간최대풍속(ws_ins_max) 또는 스방 [강우/강풍] 강풍 목록(옵션)"],
      memo: "원본 회의 문서에는 없던 칸 — 서식의 「▍강우 현황」 · 「▍순간최대 풍속(m/s)」 표. 견본 값은 가상",
      wiki: ["강수량", "순간최대풍속"], q: "강우",
      info: `<p><b>강우 현황</b> — 기간(시작~끝) 동안 시군마다 내린 비(mm)와 18개 시군 평균입니다. <b>기상청 AWS</b>는 시군 대표 지점 하나의 값, <b>스방</b>은 스마트방재 [보고서 › 강우/강풍] 화면의 시군 기간누적(일일상황보고 '강우/강풍 보고서 기준'과 같은 값)입니다. 스방은 행망 PC 에서만 받을 수 있고, 못 받으면 기상청 AWS 로 채운 뒤 끝나고 알립니다.</p>
        <p><b>순간최대 풍속</b> — 기간 중 시군의 가장 센 바람(m/s)과 상위 3곳입니다. 기상청 AWS 는 대표 지점의 일 순간최대풍속, 스방은 같은 [강우/강풍] 화면의 강풍 목록 값입니다.</p>`,
      state() { return { tag: document.querySelector("#o-rain_src .on")?.dataset.v === "bangjae" ? "강우 · 풍속 = 스방" : "강우 · 풍속 = 기상청 AWS" }; } },

    { id: "tide", n: "Ⅰ", t: "대조기 고조정보", p: 2, box: [.09, .043, .905, .182],
      src: ["국립해양조사원 조위 예측(공공데이터포털, 10분)", "4단계 기준 — khoa 고조정보"],
      memo: "[국립해양조사원] (실시간 고조정보시스템) 추출 또는 (공지사항) 매월 업데이트 되는 대조기 해안침수 주의정보 참고",
      wiki: ["대조기", "고조정보", "해안침수"], q: "대조기",
      links: [["실시간 고조정보", "https://www.khoa.go.kr/hightide/"]],
      info: `<p><b>대조기</b>는 해 · 달 · 지구가 한 줄에 서는 그믐(삭) · 보름(망) 무렵, 밀물과 썰물 차이가 가장 커지는 때입니다(대개 삭 · 망 뒤 1~3일). 바닷물이 가장 높이 차오르므로 <b>호우 · 태풍과 만조가 겹치면</b> 하천 물이 바다로 빠지지 못해 해안 저지대 침수가 커집니다.</p>
        <p><b>고조정보 4단계</b> — 조위가 지점별 기준을 넘으면 <span class="lv1">관심</span> · <span class="lv2">주의</span> · <span class="lv3">경계</span> · <span class="lv4">위험</span>. 표는 기준 시각부터 24시간 안 가장 높은 만조와, 관심 · 주의를 넘나드는 시각입니다.</p>
        <p>대조기 여부는 API 에 없어 달 나이로 셉니다(공식 공지와 하루 어긋날 수 있음). 이 소제목은 <b>호우 · 태풍 · 풍랑</b>일 때만 들어갑니다.</p>`,
      live() {
        const t = baseDate(), s = spring(t), nx = s ? null : nextSpring(t), f = d => `${d.getMonth() + 1}.${d.getDate()}.(${WD[d.getDay()]})`;
        const cuts = [["마산", 162, 182, 228, 280], ["거제도", 221, 241, 265, 290], ["통영", 280, 300, 322, 345], ["여수", 362, 382, 411, 440]];
        return `<div class="mgk ${s ? "warn" : ""}"><b>${s ? `대조기 — ${f(s[0])}~${f(s[1])}` : "대조기 해당없음"}</b> 달 나이 ${moonAge(t).toFixed(1)}일${nx ? ` · 다음 대조기 ${f(nx[0])}~` : ""}</div>
          <table class="mgt"><tr><th>지점</th><th class="lv1">관심</th><th class="lv2">주의</th><th class="lv3">경계</th><th class="lv4">위험</th></tr>
          ${cuts.map(([n, ...c]) => `<tr><td>${n}</td>${c.map(v => `<td>${v}</td>`).join("")}</tr>`).join("")}</table><small class="hint">4단계 기준 조위(cm). 실제 최고조위 · 시각은 만들 때 예측으로 계산합니다.</small>`;
      },
      state() { const k = kinds(); return k.some(x => WATER.includes(x)) ? { tag: spring(baseDate()) ? "대조기" : "대조기 해당없음" } : { drop: true, tag: "빠짐 — 호우 · 태풍 · 풍랑일 때만" }; } },

    { id: "slide", n: "Ⅰ", t: "산사태정보 현황", p: 2, box: [.09, .2, .905, .655],
      src: ["산림청 강우반영 산사태위험도(지금 판)", "브이월드 위성 · 지명", "경남 시군 경계"],
      memo: "[산림청 산사태정보시스템] 강우반영 산사태위험도",
      wiki: ["산사태", "산사태위험도", "토양함수지수"], q: "산사태",
      links: [["산사태정보시스템", "https://sansatai.forest.go.kr/mhms_pub/mhms/lndsInfo/lndsMapLivePage.do"]],
      info: `<p><b>강우반영 산사태위험도</b> — 지형 · 흙 · 숲으로 정해진 산사태 위험지도에, 지금까지 내린 비로 흙이 얼마나 물을 머금었는지(<b>토양함수지수</b>, 포화 = 100%)를 더해 <b>1~5등급</b>으로 나눈 것입니다. <b>1등급이 가장 위험</b>합니다.</p>
        <p>산림청 산사태 예보는 토양함수지수 <b>80%면 주의보, 100%면 경보</b>가 기준입니다. 원본 문장 「토양함수지수 40% 이하, 도내 산사태 위험도 5등급으로 낮음」처럼 등급 분포와 함께 씁니다.</p>
        <p>보고서는 경남 산림 픽셀의 등급 분포 한 줄 + 위험도 지도(시군별 가장 높은 등급)를 넣습니다. <b>지난 시각 판은 없어</b> 과거 기준으로 만들어도 지금 판이 들어갑니다 — 분석 시각을 문장 · 그림에 박습니다.</p>` },

    { id: "river", n: "Ⅰ", t: "하천 주요지점별 수위", p: 2, box: [.09, .675, .905, .93],
      src: ["낙동강 · 영산강 홍수통제소 실시간 수위", "지점 제원 — 관심 · 주의보 · 경보 · 심각 수위"],
      memo: "낙동강~황강 [낙동강홍수통제소] 수문–지점별자료 · 섬진강 [영산강홍수통제소] 수문–수위자료",
      wiki: ["홍수특보", "하천 수위", "홍수통제소"], q: "수위",
      links: [["낙동강홍수통제소", "https://www.nakdongriver.go.kr/"], ["영산강홍수통제소", "https://www.yeongsanriver.go.kr/"]],
      info: `<p>도내 주요 지점(적포교 · 삼랑진교 · 진주 · 하동 등 10곳)의 <b>지금 수위</b>와 단계 기준을 나란히 놓습니다. 기준은 <b>관심 → 주의보 → 경보 → 심각</b> 수위로, 홍수주의보는 계획홍수량의 약 50%, 경보는 약 70%에 해당하는 수위가 기준입니다.</p>
        <p>값이 없거나 90분 넘게 늦은 지점은 「-」, 기준 시각과 다른 지점은 표 아래 각주로 적습니다.</p>`,
      live() { return riverLive(); },
      state() {
        const r = RV.d; if (!r?.ok) return {};
        const w = r.rows.filter(x => RV_ST.indexOf(x.st) > 0);
        return { tag: w.length ? `${w.length}곳 기준 넘음 · 가장 높은 ${w.map(x => x.st).sort((a, b) => RV_ST.indexOf(a) - RV_ST.indexOf(b)).pop()}` : `지금 수위 — 기준 넘은 곳 없음` };
      } },

    { id: "open", n: "Ⅱ", t: "상황판단회의 개최", p: 3, box: [.09, .045, .9, .29], fields: ["place", "chair", "attend"],
      src: ["사유 ← 특보 첫 줄", "일시 ← 기간 끝", "장소 · 주재 · 참석 ← 이 칸"],
      wiki: ["상황판단회의", "재난안전대책본부", "비상근무"], q: "상황판단회의",
      info: `<p><b>상황판단회의</b>는 특보(예비특보 포함)가 나오거나 재난이 우려될 때, 재난안전대책본부(재대본)를 어느 단계로 운영하고 누가 비상근무를 설지 <b>정하기 위해 여는 회의</b>입니다. 담당 과장이 주재하고 관련 부서가 모여 기상 · 피해 우려 · 대응 계획을 보고 결정합니다.</p>
        <p>보고서 Ⅱ장 첫머리에 사유 · 일시 · 장소 · 회의주재 · 참석대상이 들어가고, 그 아래 결정사항 표를 회의에서 채웁니다.</p>`,
      live() {
        const a = (S.alerts || [])[0], e = val("end");
        const d = e ? new Date(e) : baseDate(), dt = `'${String(d.getFullYear()).slice(2)}. ${d.getMonth() + 1}. ${d.getDate()}.(${WD[d.getDay()]}) ${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;
        const ks = kinds().join("·") || "호우";
        return `<div class="mgpv"><div>○ 사&nbsp;&nbsp;&nbsp;&nbsp;유 : ${a ? `${esc(a.name)} 발표* 및 ` : ""}${esc(ks)} 대비 상황판단회의 개최</div>
          <div>○ 일&nbsp;&nbsp;&nbsp;&nbsp;시 : ${dt}</div><div>○ 장&nbsp;&nbsp;&nbsp;&nbsp;소 : ${esc(val("place") || "자연재난과")}</div>
          <div>○ 회의주재 : ${esc(val("chair") || "자연재난과장")}</div><div>○ 참석대상 : ${esc(val("attend") || "자연재난과, 재난상황과, 도로과")}</div></div>
          <small class="hint">이 칸들이 바뀌면 위 미리보기도 바뀝니다(실제 사유는 기간 중 특보 이력 첫 줄).</small>`;
      },
      state() { return { tag: `${val("place") || "자연재난과"} · ${val("chair") || "자연재난과장"}` }; } },

    { id: "decide", n: "Ⅱ", t: "결정사항", p: 3, box: [.09, .312, .915, .572],
      src: ["회의에서 고름 — 서식의 [  ] 는 비워 둠"],
      state() { return { tag: "회의에서 [  ] 고름" }; },
      wiki: ["재난안전대책본부", "비상근무", "대책본부 운영단계"], q: "비상근무",
      info: `<p>결정사항 표는 <b>회의 결과</b>라 미리 채우지 않고 <b>[  ]</b> 로 비워 둡니다.</p>
        <ul><li><b>① 대책본부 운영</b> — 상시대비단계 → 초기대응단계 → 비상 1 · 2 · 3단계. 특보 범위 · 세기가 커질수록 올립니다.</li>
        <li><b>② 근무편성</b> — 단계에 맞춰 나올 부서.</li><li><b>③ 현장상황관리관 파견</b> — 선제 파견 또는 상황 보아 결정.</li>
        <li><b>④ 협업기관 협력</b> · <b>⑤ 기타</b></li></ul>
        <p>원본 예: 「(비상1단계 운영시기) 기상청에서 도내 4개 시군 이상 호우주의보 발효 시, 도 재대본 비상1단계 비상근무 실시」 — 이런 결정 뒤 문단은 회의 뒤에 손으로 씁니다.</p>` },

    { id: "after", n: "Ⅱ", t: "결정 뒤 비상근무 문단", p: 3, box: [.09, .58, .915, .9],
      src: ["회의 결과 — 만든 뒤 한글에서 직접"],
      info: `<p>원본에는 결정사항 표 아래 「(7.18.(토) 20시부터 초기대응단계 비상근무 실시)」 · 「(비상1단계 운영시기) …」 · 「※ 야간 비상근무 대비 조치계획」 이 붙어 있습니다.</p>
        <p>이 문단들은 <b>회의에서 정한 결과</b>라 미리 쓸 수 없어 서식에 넣지 않았습니다 — 보고서를 만든 뒤 한글에서 결정사항 표 아래에 직접 적으세요. 원본 문장을 틀로 쓰면 됩니다.</p>`,
      state() { return { drop: true, tag: "자동으로 안 들어감 — 회의 뒤 직접" }; } },

    { id: "focus", n: "Ⅱ", t: "중점 유의사항", alt: "원본: 중점 대처계획", p: 4, box: [.09, .045, .91, .61], cm: "유의사항",
      src: ["문구 후보(template/상황판단회의_문구.json) — 고른 재난 종류로 거름"],
      info: `<p>도 · 시군이 이번 재난에 특히 챙길 일을 한 줄씩. 원본 7개 문구 + 행안부 · 언론에서 모은 후보 중에서 고릅니다. <b>○</b> 가 있는 문구는 자리를 채워 쓰고, <b>**…**</b> 는 굵게 들어갑니다.</p>
        <p>7개 + 조치계획 4개쯤이면 한 쪽에 듭니다 — 더 많으면 표어 상자가 다음 쪽으로 밀립니다.</p>`,
      state() { const n = S.cm?.유의사항?.length ?? 0; return n ? { tag: `${n}개 넣음` } : { drop: true, tag: "비어 있음 — 문구를 고르세요" }; } },

    { id: "plan", n: "Ⅱ", t: "조치계획", alt: "원본: 향후계획", p: 4, box: [.09, .622, .85, .69], cm: "조치계획",
      src: ["문구 후보 — 조치계획 묶음"],
      info: `<p>앞으로 할 일(점검 · 예찰 · 전파 · 홍보)을 적습니다. 세부 「- …」 와 주석 「※ …」 은 들여 씁니다.</p>`,
      state() { const n = S.cm?.조치계획?.length ?? 0; return n ? { tag: `${n}개 넣음` } : { drop: true, tag: "비어 있음 — 문구를 고르세요" }; } },
  ];
  /* ── 보고서별 견본 · 구역 */
  const G = { meeting: { doc: "7.18.~19. 호우 대비 상황판단회의 — 실제 회의 완성본", pages: PAGES, zones: Z } };
  const KEYS = ["daily", "outlook", "nature", "typhoon", "typhoon_meeting", "winter", "winter5", "snow", "cold"];   // guide/<키>/guide.json 이 있는 카드
  const HEAD_K = ["kinds", "title", "start", "end", "typ", "stage"];                                      // 자동 구역 — 머리(제목 · 기간) 칸
  const MG = window.MG = { cur: null, zoom: 1, key: null, g: null, zi: new Map() };
  MG.has = k => !!G[k];
  /* 자동 구역 — 번호 · (이어서) 묶기. 이어지는 쪽 구역은 왼쪽에 따로 안 나오고 앞 구역과 같이 빛난다(of) */
  function prep(g) {
    let n = 0, last = null;
    for (const z of g.zones) {
      if (z.cont && last) { z.of = last.id; last.memo.push(...(z.memo || [])); continue; }
      z.n = z.head ? "머리" : String(++n); last = z;
      z.src = z.src || []; z.memo = z.memo || [];
    }
    return g;
  }
  MG.ready = Promise.all(KEYS.map(k => fetch(`guide/${k}/guide.json`).then(r => r.ok ? r.json() : null).then(g => { if (g?.zones?.length) G[k] = prep(g); }).catch(() => {})));
  function use(k) { MG.key = k; MG.g = G[k]; MG.zi = new Map(MG.g.zones.map(z => [z.id, z])); }
  const rootOf = z => z.of || z.id;
  /* 원본 작성법 메모 — 한 상자에 번호 목록(손 메모 하나면 그대로) */
  const memoBox = z => {
    const xs = Array.isArray(z.memo) ? z.memo : z.memo ? [z.memo] : [];
    if (!xs.length) return "";
    const li = m => esc(m).replace(/\n/g, "<br>").replace(/(https?:\/\/[^\s<]+)/g, u => `<a href="#" data-url="${u}">${u.length > 60 ? u.slice(0, 57) + "…" : u}</a>`);
    return `<div class="mgmemo"><small>원본 작성법 메모${xs.length > 1 ? ` ${xs.length}` : ""}</small>${xs.length > 1 ? `<ol>${xs.map(m => `<li>${li(m)}</li>`).join("")}</ol>` : li(xs[0])}</div>`;
  };

  /* ── 왼쪽 — 서랍 본문(openDr 이 fld 를 넘긴다) */
  MG.html = (r, fld) => {
    use(r.key); MG.cur = null;
    const zs = MG.g.zones.filter(z => !z.of), opt = new Map((r.opts || []).map(o => [o.k, o]));
    if (r.key !== "meeting") {                        // 자동 구역 — 칸을 알맞은 구역에(머리 = 제목 · 기간, 기온 출처 · 그림 = 기상 구역)
      const hd = zs.find(z => z.head) || zs[0], wx = zs.find(z => /기상/.test(z.t)) || hd;
      zs.forEach(z => z.fields = []);
      for (const o of r.opts || []) (HEAD_K.includes(o.k) ? hd : /^(temp_src|pic\d)$/.test(o.k) ? wx : hd).fields.push(o.k);
    }
    zs.forEach(z => z.crops = []);                    // 그림 범위 단추 — 그 그림이 들어가는 구역에(3시간 분포도 = 분포도 구역, 풍수해 그림 셋 = 기상현황)
    const wxz = zs.find(z => /기상/.test(z.t)) || zs[0];
    for (const c of window.CROPS?.[r.key] || []) {
      const z = c[0] === "dist3h" ? zs.find(z => z.id === "rain3h") || zs.find(z => /분포도|3시간|시간대별|강우전망/.test(z.t)) || wxz
        : zs.find(z => /기상현황/.test(z.t)) || wxz;
      z.crops.push(c);
    }
    const used = new Set(zs.flatMap(z => z.fields || []));
    const rest = (r.opts || []).filter(o => !used.has(o.k));
    return `<div class="mgintro"><b>보고서 차례대로 씁니다</b><span>구역 제목을 누르면 펼쳐지고, 오른쪽 견본(${esc(MG.g.doc)})의 그 자리가 빛납니다. 오른쪽 자리를 눌러도 이리로 옵니다.</span></div>`
      // 일일상황보고 머리(제목 · 날짜)는 기준 일시로 자동 — 옵션이 없으면 구역째 뺀다
      + zs.filter(z => !(r.key === "daily" && z.head && !(z.fields || []).length && !z.crops.length)).map(z => {
        const auto = Array.isArray(z.memo), nm = auto ? z.memo.length : 0;
        return `<section class="fs mgs" data-z="${z.id}" aria-label="${esc(z.t)}">
        <div class="mgh" tabindex="0" role="button" aria-expanded="false"><span class="mgn">${esc(z.n)}</span><b>${esc(z.t)}</b>${z.alt ? `<small class="mgalt">${esc(z.alt)}</small>` : ""}${nm ? `<small class="mgalt">메모 ${nm}</small>` : ""}<span class="mgst" data-st></span><span class="sp"></span>
          ${z.info || nm ? `<button class="ic mgb" type="button" data-mgi aria-expanded="false" title="개념 · 작성법 (이게 뭔가요?)" aria-label="${esc(z.t)} 설명"><svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="9"/><path d="M12 11v6M12 7.5v.01"/></svg></button>` : ""}
          <button class="ic mgb" type="button" data-mgbig title="오른쪽 견본에서 크게" aria-label="${esc(z.t)} 견본 크게"><svg viewBox="0 0 24 24"><path d="M15 3h6v6M9 21H3v-6M21 3l-7 7M3 21l7-7"/></svg></button>
          <svg class="mgcv" viewBox="0 0 24 24" aria-hidden="true"><path d="m6 9 6 6 6-6"/></svg></div>
        ${z.src.length ? `<div class="mgsrc"><small>참고</small>${z.src.map(s => `<span>${esc(s)}</span>`).join("")}</div>` : ""}
        ${z.live ? `<div class="mgnow" data-live></div>` : ""}
        ${(z.fields || []).map(k => opt.has(k) ? fld(opt.get(k)) : "").join("")}
        ${z.crops.length ? window.cropRow(z.crops) : ""}
        ${z.cm ? `<div id="cm-${z.cm}" class="mgcm"></div>` : ""}
        ${!z.info && nm ? `<div class="mginfo" hidden>${memoBox(z)}</div>` : ""}
        ${z.info ? `<div class="mginfo" hidden>${z.info}${memoBox(z)}
          ${z.wiki || z.links ? `<div class="row">${z.wiki ? `<button class="btn sm" type="button" data-mgwiki>위키에서 보기</button>` : ""}${(z.links || []).map(([t, u]) => `<button class="btn sm" type="button" data-url="${esc(u)}">${esc(t)} ↗</button>`).join("")}</div>` : ""}
        </div>` : ""}</section>`;
      }).join("")
      + (rest.length ? `<div class="fs"><b>그 밖의 옵션</b>${rest.map(fld).join("")}</div>` : "")
      + (r.key === "meeting" ? `<div class="fs mgcmrow"><div class="row"><button class="btn" id="cm-auto" type="button">문구 종류대로 다시 고르기</button><button class="btn" id="cm-none" type="button">문구 모두 빼기</button></div></div>` : "");
  };

  /* 옵션 판 카드를 구역 안으로 — guide.json 구역의 cards(카드 제목 앞부분)대로. 판 상자(inBox) 안에서 옮기니 저장 · 바뀜 듣기는 그대로.
     구역에 맞는 카드가 없으면 메모만, 어느 구역에도 안 맞는 카드는 끝 '그 밖의 옵션'에(일일상황보고) */
  MG.adopt = inBox => {
    const g = MG.g; if (!g?.zones.some(z => z.cards) || !inBox) return;
    const db = $("db"), intro = db.querySelector(".mgintro"), secs = [...db.querySelectorAll(".mgs")];
    const cards = [...inBox.querySelectorAll(":scope > .card2")];
    if (intro) inBox.prepend(intro);
    secs.forEach(x => inBox.append(x));
    const rest = [];
    for (const c of cards) {
      const t = (c.querySelector("h3")?.firstChild?.textContent || "").trim();
      const z = g.zones.find(z => (z.cards || []).some(p => t.startsWith(p)));
      const sec = z && inBox.querySelector(`.mgs[data-z="${rootOf(z)}"]`);
      if (!sec) { rest.push(c); continue; }
      const memo = sec.querySelector(":scope > .mgmemo");
      if (memo) memo.before(c); else sec.append(c);
    }
    if (rest.length) { const d = document.createElement("div"); d.className = "fs"; d.innerHTML = "<b>그 밖의 옵션</b>"; d.append(...rest); inBox.append(d); }
  };

  /* ── 오른쪽 실시간 — 지금 자료로 채운 보고서(app/src/live.rs). 자료는 한 번 받아 두고, 왼쪽을 고칠 때마다 서식만 다시 채운다.
     쪽은 A4 에 안 맞으면 길어진다(조판은 한글에서). 견본 구역 강조는 견본 보기에서만 */
  const LIVE = new Set(window.__TAURI__ ? ["daily"] : []);   // 실시간은 PC 앱만(웹은 견본) — 서버판에는 기상청 자료를 매번 받아 그릴 길이 없다
  MG.modes = {};
  let lvSeq = 0, lvT = 0, lvUrls = [];
  MG.mode = m => {
    const box = $("mgdoc"); if (!box || !LIVE.has(MG.key)) return;
    MG.modes[MG.key] = m;
    box.querySelectorAll("[data-mgmode]").forEach(b => { const on = b.dataset.mgmode === m; b.classList.toggle("on", on); b.setAttribute("aria-selected", String(on)); });
    box.querySelector(".mglv").hidden = m !== "live"; box.querySelector(".mgsm").hidden = m === "live";
    box.querySelector("[data-mglive]").hidden = m !== "live"; box.querySelector(".mglst").textContent = m === "live" ? box.querySelector(".mglst").textContent : "견본 — 경남 홈페이지 게시본";
    if (m === "live" && !box.querySelector(".mglv img")) MG.live(false);
    else if (MG.cur) { const z = MG.zi.get(MG.cur); if (z) scrollDoc(z); }
  };
  MG.live = async fresh => {
    const box = $("mgdoc"), key = MG.key; if (!box || !LIVE.has(key) || MG.modes[key] === "sample" || typeof API === "undefined") return;
    const st = box.querySelector(".mglst"), lv = box.querySelector(".mglv"), my = ++lvSeq;
    const first = fresh || !lv.querySelector("img");
    st.textContent = first ? "기상청 · 스방 자료 받는 중… (처음 한 번 — 수십 초 걸릴 수 있습니다)" : "다시 그리는 중…";
    const pane = document.querySelector("#db .set-in"), over = pane && window.OPT ? OPT.read(pane) : {};
    let r; try { r = await API.p("opt_" + key, "실시간", [over, baseT(), !!fresh]); } catch (e) { r = { ok: false, err: e?.message || String(e) }; }
    if (my !== lvSeq || MG.key !== key) return;
    if (!r?.ok) { st.textContent = "⚠ 실시간 미리보기 실패 — " + (r?.err || "답 없음"); return; }
    const v = r.v || {};
    lvUrls.forEach(u => URL.revokeObjectURL(u));
    lvUrls = (v.pages || []).map(x => URL.createObjectURL(new Blob([x], { type: "image/svg+xml" })));
    lv.innerHTML = lvUrls.map((u, i) => `<div class="mgp" data-lp="${i}"><img src="${u}" alt="실시간 ${i + 1}쪽" draggable="false" style="display:block;width:100%"><span class="mgpn">${i + 1}쪽</span></div>`).join("");
    if (first && MG.cur) { const z = MG.zi.get(MG.cur); if (z) scrollDoc(z); }
    const warn = (v.log || []).filter(l => /^(⚠|📢)/.test(l));
    st.textContent = `${v.when || ""} 받은 자료로 · ${v.ms ?? "?"}ms${v.age > 1800 ? " · 30분 넘은 자료(↻)" : ""}${warn.length ? ` · 알림 ${warn.length}` : ""}`;
    st.title = (v.log || []).join("\n");
  };
  const liveLater = () => { if (!LIVE.has(MG.key) || MG.modes[MG.key] === "sample" || $("mgdoc")?.hidden) return; clearTimeout(lvT); lvT = setTimeout(() => MG.live(false), 500); };
  document.addEventListener("input", e => { if (e.target.closest("#db") && !e.target.closest(".crop-ov")) liveLater(); });
  document.addEventListener("change", e => { if (e.target.closest("#db") || e.target.id === "dt") liveLater(); });
  document.addEventListener("click", e => {
    const m = e.target.closest("[data-mgmode]"); if (m) { MG.mode(m.dataset.mgmode); return; }
    if (e.target.closest("[data-mglive]")) { MG.live(true); return; }
    if (e.target.closest("#db .sw2, #db .tg[data-multi] span")) liveLater();   // 켜기 단추 · 여러 고르기는 input 이 안 난다
  });

  /* ── 오른쪽 — 쪽 펼치기 */
  MG.show = (on, k) => {
    const box = $("mgdoc"); if (!box) return;
    box.hidden = !on;
    if (!on) { MG.cur = null; return; }
    if (k && MG.key !== k) use(k);
    if (box.dataset.k !== MG.key) {
      box.dataset.k = MG.key; MG.zoom = 1;
      const g = MG.g;
      const lv = LIVE.has(MG.key);
      box.innerHTML = `<div class="mgbar">${lv ? `<span class="mgmode" role="tablist" aria-label="오른쪽 보기"><button role="tab" data-mgmode="live">실시간</button><button role="tab" data-mgmode="sample">견본</button></span><button class="ic" data-mglive="1" title="기상청 · 스방 자료 새로 받기" aria-label="자료 새로 받기">↻</button><small class="mglst"></small>` : `<b>견본</b><small>${esc(g.doc)}</small>`}<span class="sp"></span>
          <button class="ic" data-mgz="-" title="작게 (Ctrl −휠)" aria-label="작게">−</button><button class="mgzv" data-mgz="0" title="쪽 너비에 맞춤">100%</button><button class="ic" data-mgz="+" title="크게 (Ctrl +휠)" aria-label="크게">+</button></div>
        <div class="mgpages" id="mgpages" tabindex="0" aria-label="견본 쪽 — 구역을 누르면 왼쪽 그 칸으로"><div class="mgin mglv" hidden></div><div class="mgin mgsm">${g.pages.map((p, i) => `<div class="mgp${p.ar > 1 ? " land" : ""}" data-p="${i}" style="aspect-ratio:${p.ar}">
          <img src="${p.src}" alt="견본 ${i + 1}쪽" loading="${i ? "lazy" : "eager"}" draggable="false"><span class="mgpn">${i + 1}쪽</span>
          ${g.zones.filter(z => z.p === i).map(z => `<div class="mgzn" data-z="${rootOf(z)}" style="left:${z.box[0] * 100}%;top:${z.box[1] * 100}%;width:${(z.box[2] - z.box[0]) * 100}%;height:${(z.box[3] - z.box[1]) * 100}%"><em>${esc(z.of ? MG.zi.get(z.of).t + " (이어서)" : z.t)}</em><i data-tag></i><div class="mglive" data-livepic></div></div>`).join("")}
        </div>`).join("")}</div></div>`;
    }
    if (LIVE.has(MG.key)) MG.mode(MG.modes[MG.key] || "live");
    MG.refresh();
    if (!MG.cur) { const f = MG.g.zones.find(z => !z.of && z.fields?.length) || MG.g.zones[0]; if (f) MG.focus(f.id, "focus"); }   // 처음엔 칸이 있는 첫 구역을 펼쳐 둔다
  };

  /* 고른 구역 — 왼쪽은 그 구역만 펼치고, 오른쪽은 강조 + 그 자리로 */
  MG.focus = (id, how) => {
    const z = MG.zi.get(id); if (!z) return;
    if (MG.cur !== id) {
      MG.cur = id;
      document.querySelectorAll(".mgs.on,.mgzn.on").forEach(e => { e.classList.remove("on"); e.querySelector(".mgh")?.setAttribute("aria-expanded", "false"); });
      document.querySelectorAll(`.mgs[data-z="${id}"],.mgzn[data-z="${id}"]`).forEach(e => { e.classList.add("on"); e.querySelector(".mgh")?.setAttribute("aria-expanded", "true"); });
      document.querySelector(".mgdoc")?.classList.add("act");
      const sec = document.querySelector(`.mgs[data-z="${id}"]`);           // 접히며 자리가 바뀌니 펼친 구역을 보이게
      if (sec && how !== "focus") requestAnimationFrame(() => sec.scrollIntoView({ behavior: "smooth", block: "nearest" }));
    }
    if (how !== "doc") scrollDoc(z);
  };
  function scrollDoc(z) {
    const pane = $("mgpages"), live = LIVE.has(MG.key) && MG.modes[MG.key] !== "sample";
    const pg = pane?.querySelector(live ? `.mglv .mgp[data-lp="${z.p}"]` : `.mgsm .mgp[data-p="${z.p}"]`); if (!pg) return;
    // 실시간 쪽은 A4 보다 길 수 있다 — 견본 자리 비율을 A4 높이로 어림(위에서부터 차례는 같다)
    const top = pg.offsetTop + z.box[1] * (live ? pg.offsetWidth * 1.4142 : pg.offsetHeight) - 40;
    const left = pg.offsetLeft + z.box[0] * pg.offsetWidth - 12;
    pane.scrollTo({ top, left: MG.zoom > 1 ? left : 0, behavior: "smooth" });
  }

  /* 옵션이 바뀌면 — 왼쪽 지금 값 · 오른쪽 딱지 · 빠짐 무늬(구역에 state · live 가 있을 때만 — 지금은 상황판단회의) */
  MG.refresh = () => {
    if (!MG.g || S.cur?.key !== MG.key) return;
    const o = typeof readOpts === "function" ? readOpts(S.cur) : {};
    for (const z of MG.g.zones) {
      if (z.of) continue;
      const st = z.state?.(o) || {};
      const sec = document.querySelector(`.mgs[data-z="${z.id}"]`);
      if (sec) {
        sec.classList.toggle("drop", !!st.drop);
        const s = sec.querySelector("[data-st]"); if (s) s.textContent = st.tag || "";
        const l = sec.querySelector("[data-live]"); if (l && z.live) l.innerHTML = z.live(o);
      }
      document.querySelectorAll(`.mgzn[data-z="${z.id}"]`).forEach(zn => {
        zn.classList.toggle("drop", !!st.drop);
        zn.querySelector("[data-tag]").textContent = st.tag || "";
        const pic = zn.querySelector("[data-livepic]"), el = z.live_pic?.(o);   // 나중 자리 — 실제 들어갈 그림(없으면 견본 그대로)
        pic.replaceChildren(...(el ? [el] : [])); zn.classList.toggle("haslive", !!el);
      });
    }
  };
  let rt = 0; const later = () => { clearTimeout(rt); rt = setTimeout(MG.refresh, 120); };

  /* 크게 보기 — 구역만 잘라 화면 가득(아래에 개념 · 메모) */
  MG.big = id => {
    const z = MG.zi.get(id); if (!z) return;
    const p = MG.g.pages[z.p], [x0, y0, x1, y1] = z.box, bw = x1 - x0, bh = (y1 - y0) / p.ar;   // 너비 1 기준 높이
    const note = (z.info || "") + memoBox(z);
    const W = Math.min(innerWidth * .92, (innerHeight * (note ? .62 : .8)) / bh * bw, 1400);
    const ov = document.createElement("div"); ov.className = "mgbig";
    ov.innerHTML = `<div class="mgbb" role="dialog" aria-label="${esc(z.t)} 크게"><div class="mgbh"><b>${esc(z.t)}</b><small>${esc((z.src || []).join(" · "))}</small><span class="sp"></span><button class="ic" data-x title="닫기 (Esc)" aria-label="닫기"><svg viewBox="0 0 24 24"><path d="M6 6l12 12M18 6 6 18"/></svg></button></div>
      <div class="mgbc" style="width:${W}px;height:${W * bh / bw}px"><img src="${p.src}" alt="" style="width:${W / bw}px;left:${-x0 * W / bw}px;top:${-y0 / p.ar * W / bw}px"></div>${note ? `<div class="mgbi" style="width:${W}px">${note}</div>` : ""}</div>`;
    const close = () => { ov.remove(); document.removeEventListener("keydown", k, true); };
    const k = e => { if (e.key === "Escape") { e.stopPropagation(); close(); } };
    ov.onclick = e => { if (e.target === ov || e.target.closest("[data-x]")) close(); };
    document.addEventListener("keydown", k, true); document.body.append(ov);
  };

  function setZoom(z) {
    MG.zoom = Math.max(1, Math.min(3, Math.round(z * 4) / 4));
    const pane = $("mgpages"); if (!pane) return;
    pane.style.setProperty("--zw", MG.zoom * 100 + "%");
    document.querySelector(".mgzv").textContent = Math.round(MG.zoom * 100) + "%";
    if (MG.cur) scrollDoc(MG.zi.get(MG.cur));
  }

  /* ── 이벤트 — 올려 두기만으로는 펼치지 않는다(접고 펼 때 자리가 바뀌어 마우스 밑이 흔들린다) */
  document.addEventListener("focusin", e => { const s = e.target.closest?.(".mgs"); if (s) MG.focus(s.dataset.z, "focus"); });
  document.addEventListener("keydown", e => { if ((e.key === "Enter" || e.key === " ") && e.target.classList?.contains("mgh")) { e.preventDefault(); MG.focus(e.target.closest(".mgs").dataset.z); } });
  document.addEventListener("click", e => {
    const zn = e.target.closest(".mgzn"); if (zn) { MG.focus(zn.dataset.z, "doc"); return; }
    const zb = e.target.closest("[data-mgz]"); if (zb) { const v = zb.dataset.mgz; setZoom(v === "0" ? 1 : MG.zoom + (v === "+" ? .25 : -.25)); return; }
    const s = e.target.closest(".mgs"); if (!s) return;
    const id = s.dataset.z, z = MG.zi.get(id);
    if (e.target.closest("[data-mgi]")) { const b = e.target.closest("[data-mgi]"), inf = s.querySelector(".mginfo"); inf.hidden = !inf.hidden; b.setAttribute("aria-expanded", String(!inf.hidden)); }
    else if (e.target.closest("[data-mgbig]")) MG.big(id);
    else if (e.target.closest("[data-mgwiki]")) window.wikiFind?.(z.wiki, z.q);
    MG.focus(id);
    later();
  });
  document.addEventListener("dblclick", e => { const zn = e.target.closest(".mgzn"); if (zn) MG.big(zn.dataset.z); });
  document.addEventListener("input", e => { if (e.target.closest("#db")) later(); });
  document.addEventListener("change", e => { if (e.target.closest("#db")) later(); });
  document.addEventListener("wheel", e => {
    if (!(e.ctrlKey || e.metaKey) || !e.target.closest("#mgpages")) return;
    e.preventDefault(); setZoom(MG.zoom + (e.deltaY < 0 ? .25 : -.25));
  }, { passive: false });
})();
