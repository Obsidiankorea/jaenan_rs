"use strict";
/* [위키] — 재난업무 LLM 위키(볼트 md, 파이썬 webui/wiki.py 가 읽어 준다) 를 읽는 화면. 옵시디언 배치를 따른다.
   왼쪽 탭: 파일 탐색기 · 검색(치는 대로, #태그) · 태그 | 가운데: 위키 홈(허브 카드) · 글([[링크]] · 콜아웃)
   | 오른쪽: 로컬 그래프(크게) + 상위 · 하위 글 · 백링크 · 나가는 링크 · 개요. 패널 경계를 끌어 너비 조절, 접기(Ctrl+[ ]).
   Ctrl+G: 그래프 크게(지금 글 둘레 → 분류 → 전체 지도). 들어가면 창을 넓히고 왼쪽 메뉴를 걷는다(나오면 되돌림).
   라이브러리는 static/vendor(marked · DOMPurify · force-graph) — 인터넷 없이. 고른 탭 · 너비 · 접기는 이 PC 에 기억. */
(() => {
  const COL = { "이력": "#ff7a6b", "판례": "#c792ea", "대피": "#ffcb6b", "기준": "#5ec3ee", "체계": "#82aaff", "복구": "#3fb98a", "운영": "#f78c6c",
    "풍수해 기타": "#a3b4c8", "풍수해": "#a3b4c8", "사회재난": "#ff5d8f", "대응 카드": "#ff9e64", "공통": "#89ddff", "안전관리": "#c3e88d", "도구": "#e8a23a",
    "proposals": "#b39ddb", "목차": "#c9d6e4", "뷰": "#d4bfff" };
  const col = g => COL[g] || "#9fb0c3";
  const css = v => getComputedStyle(document.documentElement).getPropertyValue(v).trim() || "#0b1017";
  const HOME = "\u0000홈";                                    // 위키 홈(가짜 글 id)
  const W = { D: null, byId: null, cur: null, at: null, hist: [], fut: [], hits: [], sel: 0, mini: null, map: null, exp: new Set() };
  const store = (k, v) => { try { v === undefined ? localStorage.removeItem(k) : localStorage.setItem(k, v); } catch {} };
  const load_ = k => { try { return localStorage.getItem(k); } catch { return null; } };
  const lk = x => `<button class="wlk" data-n="${esc(x.id)}"><i style="background:${col(x.group)}"></i>${esc(x.id)}</button>`;

  /* ── 들어가기 · 나오기 */
  async function enter() {
    document.body.classList.add("wiki-on");
    document.querySelectorAll(".nav[data-v],[data-side]").forEach(b => b.classList.remove("on"));
    $("wiki-nav").classList.add("on");
    if (typeof closeDr === "function") closeDr();
    if (!S.max) { S.autoMax = true; setMax(true); }
    W.name = W.name || $("brand").textContent; $("brand").textContent = "위키"; document.title = "위키";
    vRead();
    if (!W.D) await load(); else { setTimeout(redrawMini, 250); verCheck(); }
  }
  function leave() {
    if (!document.body.classList.contains("wiki-on")) return;
    document.body.classList.remove("wiki-on"); $("wiki-nav").classList.remove("on"); mapClose();
    $("brand").textContent = W.name; document.title = W.name;
    if (!document.querySelector(".nav[data-v].on")) (document.querySelector(`.nav[data-v="${CSS.escape(S.view)}"]`) || document.querySelector('.nav[data-v="all"]'))?.classList.add("on");
    if (S.autoMax) { S.autoMax = false; setMax(false); }
  }
  $("wiki-nav").onclick = enter;
  $("wback").onclick = leave;
  document.addEventListener("click", e => { if (e.target.closest(".nav[data-v],[data-side],#set-open")) leave(); }, true);

  async function load() {
    $("win2").innerHTML = `<div class="wempty">위키를 읽는 중…</div>`;
    let d;
    try { d = await API.wiki(); } catch (e) { d = { err: e.message || String(e) }; }
    if (!d || d.err) {
      $("win2").innerHTML = `<div class="wempty"><b>위키를 못 열었습니다</b>${esc(d?.err || "")}${d?.src === "server" ? `<div style="margin-top:12px"><button class="btn" id="wretry">서버에서 다시 받기</button></div>` : ""}</div>`;
      if ($("wretry")) $("wretry").onclick = async () => { $("wretry").disabled = true; $("wretry").textContent = "받는 중…"; await API.wiki_update?.(); await load(); };
      return;
    }
    W.D = d; W.byId = new Map(d.nodes.map(n => [n.id, n]));
    d.nodes.forEach(n => { n.nb = new Set(); n.back = []; n.outs = []; n.ups = []; n.downs = []; n._t = n.id.toLowerCase(); n._a = n.aliases.join(" ").toLowerCase(); n._g = n.tags.join(" ").toLowerCase(); n._b = n.body.toLowerCase(); });
    d.links.forEach(l => { const a = W.byId.get(l.source), b = W.byId.get(l.target); a.nb.add(b); b.nb.add(a); b.back.push(a); a.outs.push(b); });
    W.L = [...d.links];                                        // 그래프에 그릴 선 — 본문 링크 + 상위 글(머리말 up)
    d.nodes.forEach(n => n.up.forEach(id => { const p = W.byId.get(id); n.ups.push(p); p.downs.push(n); n.nb.add(p); p.nb.add(n); W.L.push({ source: n.id, target: id, up: 1 }); }));
    d.nodes.forEach(n => n.downs.sort((a, b) => a.id.localeCompare(b.id, "ko")));
    W.tags = new Map(); d.nodes.forEach(n => n.tags.forEach(t => W.tags.set(t, (W.tags.get(t) || 0) + 1)));
    W.hubs = d.nodes.filter(n => n.type === "홈" && !n.id.startsWith("index")).sort((a, b) => b.back.length - a.back.length);
    W.cards = d.nodes.filter(n => n.type === "대응카드");
    idle(); tags(); tree(); open(HOME);
    verCheck();
  }
  /* ── 위키 판 — 출처가 서버면 이 PC 사본의 판을 보이고, 서버에 새 판이 있으면 [업데이트](노트북이 올린 판) */
  const 판글 = at => String(at || "").replace(/^\d{4}-(\d\d)-(\d\d)/, "$1.$2").slice(0, 11);
  async function verCheck() {
    const b = $("wver");
    if (W.D?.src !== "server") { b.hidden = true; return; }
    const L = W.D.local;
    b.hidden = false; b.classList.remove("new"); b.disabled = false;
    b.textContent = L?.at ? `${판글(L.at)} 판` : "판 모름"; b.title = "이 PC 사본 — 서버 판 확인 중…";
    const r = await API.wiki_status?.().catch(() => null);
    if (!r?.ok) { b.title = `서버 판을 못 봤습니다 — ${r?.err || ""}`; return; }
    if (r.newer && r.server) {
      b.classList.add("new"); b.textContent = `새 판 ${판글(r.server.at)} · 업데이트`;
      b.title = `서버에 새 판(${r.server.at} · 글 ${r.server.files}개)이 있습니다 — 눌러서 받기`;
    } else b.title = r.server ? `서버와 같은 판(${r.server.at}) — 눌러서 다시 확인` : `서버 판을 못 봤습니다 — ${r.err || ""}`;
  }
  $("wver").onclick = async () => {
    const b = $("wver");
    if (!b.classList.contains("new")) { verCheck(); return; }
    b.disabled = true; b.textContent = "받는 중…";
    const r = await API.wiki_update?.().catch(e => ({ ok: false, err: e.message }));
    if (!r?.ok) { b.disabled = false; b.textContent = "업데이트 실패"; b.title = r?.err || ""; toast?.(`<b style="color:var(--bad)">위키 업데이트 실패</b> ${esc(r?.err || "")}`, 7000); return; }
    const cur = W.cur?.id; W.D = null; await load(); if (cur && W.byId?.has(cur)) open(cur);
    toast?.(`<b>✓</b> 위키를 ${esc(판글(r.server?.at))} 판으로 바꿨습니다`, 5000);
  };
  const 찾기 = t => { t = t.trim(); const b = t.split("/").pop(); return W.byId.has(t) ? t : W.D.alias[t] || (W.byId.has(b) ? b : null); };

  /* ── 검색 — 치는 대로. 낱말이 모두 들어야, 제목 > 별칭 > 태그 > 본문. #태그 는 태그로만 */
  function search(q) {
    if (!W.D) return;
    const t0 = performance.now(), words = q.toLowerCase().split(/\s+/).filter(Boolean);
    if (!words.length) { idle(); return; }
    const hits = [];
    for (const n of W.D.nodes) {
      let s = 0, ok = true;
      for (const w of words) {
        if (w.startsWith("#")) { const t = w.slice(1); if (t && n.tags.some(x => x.toLowerCase().includes(t))) s += 30; else { ok = false; break; } continue; }
        const ws = n._t === w ? 120 : n._t.startsWith(w) ? 90 : n._t.includes(w) ? 70 : n._a.includes(w) ? 45 : n._g.includes(w) ? 30 : n._b.includes(w) ? 8 + Math.min(10, n._b.split(w).length) : 0;
        if (!ws) { ok = false; break; } s += ws;
      }
      if (ok) hits.push([s + Math.min(n.deg, 40) / 10, n]);
    }
    hits.sort((a, b) => b[0] - a[0]); W.hits = hits.map(x => x[1]); W.sel = 0;
    $("wqs").innerHTML = `<b>${W.hits.length}개</b><span>${(performance.now() - t0).toFixed(1)}ms · ${W.D.nodes.length}개 글에서</span>`;
    const pw = words.filter(w => !w.startsWith("#"));
    const re = pw.length ? new RegExp(pw.map(w => w.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")).join("|"), "gi") : null;
    const mk = s => re ? esc(String(s).replace(re, m => `\u0001${m}\u0002`)).replace(/\u0001/g, "<mark>").replace(/\u0002/g, "</mark>") : esc(s);
    $("wres").innerHTML = W.hits.slice(0, 80).map((n, i) => {
      let sn = n.summary;
      const w = pw.find(w => n._b.includes(w) && !n._t.includes(w));
      if (w) { const k = n._b.indexOf(w); sn = (k > 30 ? "…" : "") + n.body.slice(Math.max(0, k - 30), k + 70).replace(/[#>*|\[\]`]/g, " ").replace(/\s+/g, " "); }
      return `<button class="wr1${i === 0 ? " on" : ""}${n === W.cur ? " cur" : ""}" data-n="${esc(n.id)}" role="option"><b><i style="background:${col(n.group)}"></i><span>${mk(n.id)}</span></b><small>${mk(sn || n.sub)}</small></button>`;
    }).join("") || `<div class="wsec">찾는 글이 없습니다</div>`;
  }
  function idle() {
    W.hits = [];
    $("wqs").innerHTML = W.D ? `<span>${W.D.nodes.length}개 글 · 태그 ${W.tags.size}개</span>` : "";
    $("wres").innerHTML = `<div class="wsec">제목 · 본문 · 별칭을 칩니다. 띄어 쓰면 낱말이 모두 든 글만.<br><b>#태그</b> 는 태그로만 거릅니다. ↑↓ 로 고르고 Enter.</div>`;
  }
  $("wq").oninput = e => search(e.target.value);
  $("wq").onkeydown = e => {
    const rs = [...document.querySelectorAll("#wres .wr1")]; if (!rs.length) return;
    if (e.key === "ArrowDown" || e.key === "ArrowUp") { e.preventDefault(); W.sel = (W.sel + (e.key === "ArrowDown" ? 1 : -1) + rs.length) % rs.length; rs.forEach((r, i) => r.classList.toggle("on", i === W.sel)); rs[W.sel].scrollIntoView({ block: "nearest" }); }
    if (e.key === "Enter") { e.preventDefault(); open(rs[Math.min(W.sel, rs.length - 1)].dataset.n); }
  };
  $("wres").onclick = e => { const r = e.target.closest("[data-n]"); if (r) open(r.dataset.n); };
  function searchFor(q) { if ($("wikiv").classList.contains("nl")) fold("l", false); ltab("search"); $("wq").value = q; search(q); $("wq").focus(); }
  const tagSearch = t => searchFor("#" + t);

  /* ── 파일 탐색기 — 볼트 폴더 그대로(폴더 먼저, 가나다). 지금 글의 폴더는 펼친다 */
  function tree() {
    if (!W.D) return;
    const root = { d: new Map(), f: [] };
    for (const n of W.D.nodes) {
      const parts = n.path.split("/"); parts.pop();
      let at = root, p = "";
      for (const x of parts) { p = p ? p + "/" + x : x; if (!at.d.has(x)) at.d.set(x, { d: new Map(), f: [], p }); at = at.d.get(x); }
      at.f.push(n);
    }
    const cnt = t => t.f.length + [...t.d.values()].reduce((s, x) => s + cnt(x), 0), ko = (a, b) => a.localeCompare(b, "ko");
    const draw = t => [...t.d].sort((a, b) => ko(a[0], b[0])).map(([name, s]) => {
      const op = W.exp.has(s.p);
      return `<button class="wtf" data-f="${esc(s.p)}" aria-expanded="${op}" role="treeitem"><svg viewBox="0 0 24 24"><path d="m6 9 6 6 6-6"/></svg>${esc(name)}<em>${cnt(s)}</em></button>${op ? `<div class="wtk" role="group">${draw(s)}</div>` : ""}`;
    }).join("") + t.f.sort((a, b) => ko(a.id, b.id)).map(n => `<button class="wtn${n === W.cur ? " cur" : ""}" data-n="${esc(n.id)}" role="treeitem" title="${esc(n.id)}">${esc(n.id)}</button>`).join("");
    $("wfh").textContent = `파일 ${W.D.nodes.length}개`;
    $("wtree").innerHTML = draw(root);
    $("wtree").querySelector(".wtn.cur")?.scrollIntoView({ block: "nearest" });
  }
  $("wtree").onclick = e => {
    const f = e.target.closest("[data-f]"); if (f) { W.exp.has(f.dataset.f) ? W.exp.delete(f.dataset.f) : W.exp.add(f.dataset.f); tree(); return; }
    const n = e.target.closest("[data-n]"); if (n) open(n.dataset.n);
  };
  /* ── 태그 — 많이 쓴 순. 누르면 검색 탭에서 그 태그 글 */
  function tags() {
    $("wth").textContent = `태그 ${W.tags.size}개`;
    $("wtagl").innerHTML = [...W.tags].sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0], "ko")).map(([t, c]) => `<button data-t="${esc(t)}"><b>#</b>${esc(t)}<em>${c}</em></button>`).join("");
  }
  $("wtagl").onclick = e => { const t = e.target.closest("[data-t]"); if (t) tagSearch(t.dataset.t); };

  /* ── 탭 */
  function ltab(k) {
    document.querySelectorAll("[data-lt]").forEach(b => b.setAttribute("aria-selected", String(b.dataset.lt === k)));
    document.querySelectorAll("[data-lp]").forEach(p => p.classList.toggle("on", p.dataset.lp === k));
    store("wtab-l", k);
    if (k === "search") setTimeout(() => $("wq").focus(), 0);
  }
  function rtab(k) {
    document.querySelectorAll("[data-rt]").forEach(b => b.setAttribute("aria-selected", String(b.dataset.rt === k)));
    document.querySelectorAll("[data-rp]").forEach(p => p.classList.toggle("on", p.dataset.rp === k));
    store("wtab-r", k);
  }
  document.querySelectorAll("[data-lt]").forEach(b => b.onclick = () => ltab(b.dataset.lt));
  document.querySelectorAll("[data-rt]").forEach(b => b.onclick = () => rtab(b.dataset.rt));
  ltab(["files", "tags"].includes(load_("wtab-l")) ? load_("wtab-l") : "files");
  rtab(["up", "back", "out", "toc"].includes(load_("wtab-r")) ? load_("wtab-r") : "back");

  /* ── 글 — md → html(살균). [[링크]] · ![[끼워넣기]] · > [!콜아웃] */
  function render(n) {
    const md = n.body.replace(/!\[\[([^\]]+)\]\]/g, (m, t) => `\n<div class="wemb">옵시디언 끼워 넣기 <b>${esc(t)}</b> — 런처에서는 아직 못 보여 줍니다(옵시디언 Bases 표 · 그림).</div>\n`)
      .replace(/\[\[([^\]|#^]+)([#^][^\]|]*)?(?:\|([^\]]*))?\]\]/g, (m, t, h, a) => { const id = 찾기(t);
        return `<a class="wlink${id ? "" : " no"}" data-w="${esc(id || "")}" title="${esc(id || "위키에 없는 글: " + t)}">${esc(a || t.split("/").pop() + (h && h[0] === "#" ? " › " + h.slice(1) : ""))}</a>`; });
    const box = document.createElement("div");
    box.innerHTML = DOMPurify.sanitize(marked.parse(md), { ADD_ATTR: ["data-w"] });
    box.querySelectorAll("a[href]").forEach(a => { a.dataset.href = a.getAttribute("href"); a.removeAttribute("href"); a.title = a.dataset.href; });   // 바깥 주소로 창이 옮겨 가지 않게
    box.querySelectorAll("blockquote").forEach(q => {
      const p = q.firstElementChild, m = p && p.innerHTML.match(/^\[!(\w+)\][+-]?\s*([^\n<]*)/); if (!m) return;
      const d = document.createElement("div"); d.className = "wco " + m[1].toLowerCase();
      p.innerHTML = p.innerHTML.slice(m[0].length).replace(/^\s*<br>/, "");
      d.innerHTML = `<div class="ct">${esc(m[2] || m[1])}</div>` + q.innerHTML; q.replaceWith(d);
    });
    box.querySelectorAll("h2,h3").forEach((h, i) => h.id = "wh" + i);
    box.className = "wmd";
    return box;
  }
  /* 상위 글(up) — 상위 글마다 한 줄: 맨 위 글에서 바로 위 글까지(그 위로는 첫째 상위를 따라, 돌고 돌면 멈춘다) */
  function trails(n) {
    const rows = n.ups.map(p => { const t = []; for (; p && p !== n && !t.includes(p); p = p.ups[0]) t.unshift(p);
      return `<div>${t.map(x => `<button data-n="${esc(x.id)}">${esc(x.id)}</button>`).join("<i>›</i>")}</div>`; });
    return rows.length ? `<nav class="wup" aria-label="상위 글">${rows.join("")}</nav>` : "";
  }
  /* 오른쪽 [상위 · 하위 글] */
  function kin(n) {
    const part = (t, v) => v.length ? `<div class="wph">${t} ${v.length}개</div>${v.map(lk).join("")}` : "";
    $("wun").textContent = n ? n.ups.length + n.downs.length : "";
    $("wul").innerHTML = n && part("상위 글", n.ups) + part("하위 글", n.downs) || `<div class="wlk">없음</div>`;
  }
  function open(id, how) {
    if (id !== HOME && !W.byId?.has(id)) return;
    if (W.ed && !edClose()) return;                            // 고치던 글이 있으면 묻는다
    $("wedit").hidden = id === HOME;
    if (W.at && how !== "nav" && W.at !== id) { W.hist.push(W.at); W.fut.length = 0; }
    W.at = id;
    $("wbk").disabled = !W.hist.length; $("wfw").disabled = !W.fut.length;
    $("wdoc").scrollTop = 0;
    if (id === HOME) { home(); return; }
    const n = W.byId.get(id); W.cur = n;
    $("win2").className = "wdin";
    $("wcr").textContent = n.sub ? `${n.sub} › ${n.id}` : n.id;
    $("win2").innerHTML = `${trails(n)}<h1 class="wtt">${esc(n.id)}</h1><div class="wmeta">${n.type ? `<span>${esc(n.type)}</span>` : ""}${n.updated ? `<span>${esc(n.updated)} 고침</span>` : ""}${n.tags.map(t => `<button class="wtag" data-t="${esc(t)}">#${esc(t)}</button>`).join("")}</div>
      ${n.summary ? `<div class="wsum">${esc(n.summary)}</div>` : ""}`;
    const box = render(n); $("win2").appendChild(box);
    $("wtoc").innerHTML = [...box.querySelectorAll("h2,h3")].map(h => `<a class="${h.tagName.toLowerCase()}" data-h="${h.id}">${esc(h.textContent)}</a>`).join("") || `<div class="wlk">제목 없음</div>`;
    const back = [...new Set(n.back)].sort((a, b) => b.deg - a.deg), outs = [...new Set(n.outs)];
    $("wbn").textContent = back.length; $("won").textContent = outs.length;
    kin(n);
    $("wbl").innerHTML = back.map(lk).join("") || `<div class="wlk">없음</div>`;
    $("wol").innerHTML = outs.map(lk).join("") || `<div class="wlk">없음</div>`;
    const ps = n.path.split("/"); ps.pop(); ps.reduce((p, x) => { p = p ? p + "/" + x : x; W.exp.add(p); return p; }, "");
    tree(); mini();
    document.querySelectorAll("#wres .wr1").forEach(r => r.classList.toggle("cur", r.dataset.n === id));
  }
  /* ── 위키 홈 — 분야 입구(허브 글) · 상황실 대응 카드 · 많이 찾는 글 · 최근 바뀐 글 */
  function home() {
    W.cur = null;
    const D = W.D, idx = W.byId.get("index"), last = D.nodes.map(n => n.updated).filter(Boolean).sort().pop() || "";
    const card = n => `<button class="wpc" data-n="${esc(n.id)}" style="--c:${col(n.group)}"><b>${esc(n.id)}</b><p>${esc(n.summary || "")}</p><small>${esc(n.sub || "목차")} · 이어진 글 ${n.nb.size}</small></button>`;
    const often = D.nodes.filter(n => n.type !== "홈" && !n.id.startsWith("index") && n.id !== "log").sort((a, b) => b.back.length - a.back.length).slice(0, 8);
    const recent = D.nodes.filter(n => n.updated).sort((a, b) => b.updated.localeCompare(a.updated) || b.deg - a.deg).slice(0, 8);
    const row = (n, em) => `<button data-n="${esc(n.id)}"><i style="background:${col(n.group)}"></i>${esc(n.id)}<em>${esc(em)}</em></button>`;
    $("win2").className = "wdin home";
    $("wcr").textContent = "위키 홈";
    $("win2").innerHTML = `<div class="wph1"><h1>재난업무 위키</h1><p>${esc(idx?.summary || "재난 업무 자료를 정리한 위키")}</p>
        <label class="wpsrch"><svg viewBox="0 0 24 24"><circle cx="11" cy="11" r="6.5"/><path d="m20 20-4-4"/></svg><input id="wpq" placeholder="무엇을 찾을까요? — 예: 호우경보 비상단계, 산사태 대피, #판례" aria-label="위키 찾기"><kbd>Ctrl K</kbd></label>
        <div class="wpst"><span>글 <b>${D.nodes.length}</b></span><span>링크 <b>${D.links.length}</b></span><span>태그 <b>${W.tags.size}</b></span>${last ? `<span>마지막 고침 <b>${esc(last)}</b></span>` : ""}</div>
        <button class="wai-tip" data-ai-open="1"><b>AI 에 넣어 쓰세요</b> 이 위키를 ChatGPT · Claude · 기관 AI 의 참고 자료로 올리면, 위키를 근거로 출처를 달아 답합니다 — 올리는 법 · 지시문 · 업데이트 보기 ›</button></div>
      <div class="wpsec"><h2>분야 입구</h2><small>질문은 여기서 시작합니다</small></div><div class="wpgrid">${W.hubs.map(card).join("")}</div>
      ${W.cards.length ? `<div class="wpsec"><h2>상황실 대응 카드</h2><small>신고가 들어왔을 때 바로 볼 것</small></div><div class="wpgrid">${W.cards.map(n => card(n).replace('class="wpc"', 'class="wpc" data-card="1"').replace(/--c:[^"]+/, "--c:var(--warn)")).join("")}</div>` : ""}
      <div class="wp2"><div><div class="wpsec"><h2>많이 찾는 글</h2><small>가리키는 글이 많은 순</small></div><div class="wpl">${often.map(n => row(n, `백링크 ${n.back.length}`)).join("")}</div></div>
        <div><div class="wpsec"><h2>최근 바뀐 글</h2></div><div class="wpl">${recent.map(n => row(n, n.updated)).join("")}</div></div></div>
      <div class="wpft">${["index", "index-대응", "log", "LLM 위키 사용법"].filter(x => W.byId.has(x)).map(x => `<a data-n="${esc(x)}">${esc({ index: "전체 목차", "index-대응": "상황실 대응 입구", log: "바뀐 것(log)" }[x] || x)}</a>`).join("")}</div>`;
    $("wpq").oninput = e => { const v = e.target.value; if (v.trim()) searchFor(v); };
    $("wbn").textContent = ""; $("won").textContent = W.hubs.length;
    kin(idx);
    $("wbl").innerHTML = `<div class="wlk">위키 홈 — 분야 입구를 고르세요</div>`;
    $("wol").innerHTML = W.hubs.map(lk).join("");
    $("wtoc").innerHTML = ["분야 입구", "상황실 대응 카드", "많이 찾는 글", "최근 바뀐 글"].map(t => `<a>${t}</a>`).join("");
    tree(); mini();
  }
  $("win2").onclick = e => {
    const a = e.target.closest("a.wlink"); if (a) { if (a.dataset.w) open(a.dataset.w); return; }
    const x = e.target.closest("a[data-href]"); if (x) { toast(`바깥 주소입니다 — ${esc(x.dataset.href)}`, 5000); return; }
    const t = e.target.closest("[data-t]"); if (t) { tagSearch(t.dataset.t); return; }
    const n = e.target.closest("[data-n]"); if (n) open(n.dataset.n);
  };
  $("wul").onclick = $("wbl").onclick = $("wol").onclick = e => { const b = e.target.closest("[data-n]"); if (b) open(b.dataset.n); };
  $("wtoc").onclick = e => { const a = e.target.closest("[data-h]"); if (a) document.getElementById(a.dataset.h)?.scrollIntoView({ behavior: "smooth" }); };
  $("wbk").onclick = () => { if (!W.hist.length) return; W.fut.push(W.at); open(W.hist.pop(), "nav"); };
  $("wfw").onclick = () => { if (!W.fut.length) return; W.hist.push(W.at); open(W.fut.pop(), "nav"); };
  $("whome").onclick = () => open(HOME);

  /* ── 패널 — 접기(Ctrl+[ ]) · 경계를 끌어 너비(← → 키로도). 이 PC 에 기억 */
  const V = $("wikiv"), LIM = { l: [180, 480], r: [240, 640] };
  function fold(side, on) {
    const k = side === "l" ? "nl" : "nr", b = $(side === "l" ? "wtl" : "wtr");
    on = on ?? !V.classList.contains(k);
    V.classList.toggle(k, on); b.setAttribute("aria-expanded", String(!on));
    b.title = `${side === "l" ? "왼쪽" : "오른쪽"} 패널 ${on ? "펴기" : "접기"} (Ctrl+${side === "l" ? "[" : "]"})`;
    store("wfold-" + side, on ? "1" : undefined);
    if (side === "r" && !on) setTimeout(redrawMini, 230);
  }
  function width(side, px, save) {
    const [lo, hi] = LIM[side]; px = Math.round(Math.max(lo, Math.min(hi, px)));
    V.style.setProperty(side === "l" ? "--wl" : "--wr", px + "px");
    if (save) store("wwidth-" + side, String(px));
    return px;
  }
  $("wtl").onclick = () => fold("l"); $("wtr").onclick = () => fold("r");
  if (load_("wfold-l")) fold("l", true); if (load_("wfold-r")) fold("r", true);
  for (const s of ["l", "r"]) { const v = +load_("wwidth-" + s); if (v) width(s, v); }
  for (const [id, side] of [["wsl", "l"], ["wsr", "r"]]) {
    const h = $(id);
    h.onpointerdown = e => {
      e.preventDefault(); h.setPointerCapture(e.pointerId); V.classList.add("drag"); h.classList.add("on");
      const box = V.getBoundingClientRect();
      h.onpointermove = ev => width(side, side === "l" ? ev.clientX - box.left : box.right - ev.clientX);
      h.onpointerup = ev => { h.onpointermove = h.onpointerup = null; V.classList.remove("drag"); h.classList.remove("on");
        width(side, side === "l" ? ev.clientX - box.left : box.right - ev.clientX, true); redrawMini(); };
    };
    h.ondblclick = () => { V.style.removeProperty(side === "l" ? "--wl" : "--wr"); store("wwidth-" + side); setTimeout(redrawMini, 230); };   // 두 번 누르면 기본 너비
    h.onkeydown = e => {
      if (e.key !== "ArrowLeft" && e.key !== "ArrowRight") return;
      e.preventDefault();
      const cur = parseInt(getComputedStyle(V).getPropertyValue(side === "l" ? "--wl" : "--wr")) || (side === "l" ? 260 : Math.round(V.clientWidth * .34));
      width(side, cur + (e.key === "ArrowRight" ? 1 : -1) * (side === "l" ? 20 : -20), true); redrawMini();
    };
  }

  /* ── 본문 글자 크기 — 80~160%, 10% 씩. 이 PC 에 기억 */
  function zoom(z) {
    z = Math.round(Math.max(.8, Math.min(1.6, z)) * 10) / 10;
    V.style.setProperty("--wz", z); $("wz0").textContent = Math.round(z * 100) + "%";
    store("wzoom", z === 1 ? undefined : String(z)); W.z = z;
  }
  zoom(+load_("wzoom") || 1);
  $("wzm").onclick = () => zoom(W.z - .1); $("wzp").onclick = () => zoom(W.z + .1); $("wz0").onclick = () => zoom(1);
  $("wdoc").addEventListener("wheel", e => { if (!e.ctrlKey) return; e.preventDefault(); zoom(W.z + (e.deltaY < 0 ? .1 : -.1)); }, { passive: false });

  /* ── 키 — Ctrl K 검색 · Ctrl G 그래프 · Ctrl [ ] 패널 · Alt ←→ · Alt H 홈 · Alt Home 보고서로 · Esc 그래프 닫기 */
  document.addEventListener("keydown", e => {
    if (!document.body.classList.contains("wiki-on")) return;
    if (W.ed && e.target.id === "wedt") return;               // 편집 중 — 편집기가 키를 받는다(edKey)
    const k = e.key.toLowerCase();
    if ((e.ctrlKey || e.metaKey) && k === "e" && W.cur && !W.ed) { e.preventDefault(); edOpen(W.cur); return; }
    if ((e.ctrlKey || e.metaKey) && k === "k") { e.preventDefault(); e.stopImmediatePropagation(); searchFor($("wq").value); $("wq").select(); }
    else if ((e.ctrlKey || e.metaKey) && ["=", "+", "-", "_", "0"].includes(e.key) && !$("wmap").classList.contains("on")) { e.preventDefault(); e.stopImmediatePropagation(); zoom(e.key === "0" ? 1 : W.z + (e.key === "-" || e.key === "_" ? -.1 : .1)); }
    else if ((e.ctrlKey || e.metaKey) && k === "g") { e.preventDefault(); $("wmap").classList.contains("on") ? mapClose() : mapOpen(); }
    else if (e.ctrlKey && e.key === "[") { e.preventDefault(); fold("l"); }
    else if (e.ctrlKey && e.key === "]") { e.preventDefault(); fold("r"); }
    else if (e.altKey && e.key === "ArrowLeft") { e.preventDefault(); $("wbk").click(); }
    else if (e.altKey && e.key === "ArrowRight") { e.preventDefault(); $("wfw").click(); }
    else if (e.altKey && k === "h") { e.preventDefault(); open(HOME); }
    else if (e.altKey && e.key === "Home") { e.preventDefault(); leave(); }
    else if (e.key === "Escape" && $("wmap").classList.contains("on")) { e.stopImmediatePropagation(); mapClose(); }
  }, true);

  /* ── 그래프 그리기(공통) — 점 · 빛 · 이름. 로컬 그래프와 크게 보기가 같이 쓴다 */
  function painter(G, opt) {
    return (n, ctx, s) => {
      const r = opt.R(n); if (!isFinite(n.x) || !isFinite(n.y) || !isFinite(r)) return;
      const dim = G.hiN.size && !G.hiN.has(n), c = col(n.kind === "g" ? n.id : n.group);
      ctx.globalAlpha = dim ? .14 : n.ghost ? .5 : 1;
      if (!dim && (n.me || n.kind === "g" || G.hiN.has(n) || n.hub)) {
        const g = ctx.createRadialGradient(n.x, n.y, r * .5, n.x, n.y, r * 2.6); g.addColorStop(0, c + "66"); g.addColorStop(1, c + "00");
        ctx.fillStyle = g; ctx.beginPath(); ctx.arc(n.x, n.y, r * 2.6, 0, 7); ctx.fill();
      }
      ctx.fillStyle = c; ctx.beginPath(); ctx.arc(n.x, n.y, r, 0, 7); ctx.fill();
      if (n.me || n === G.hover) { ctx.strokeStyle = css("--ink"); ctx.lineWidth = 1.6 / s; ctx.stroke(); }
      const big = n.kind === "g";
      if (big || opt.label(n, s, dim)) {
        const fs = (big ? 14 : n.me ? opt.fs + 1.5 : opt.fs) / Math.min(s, big ? 1.4 : 2.4);
        ctx.font = `${big || n.me || n === G.hover ? 700 : 500} ${fs}px Pretendard, Malgun Gothic`; ctx.textAlign = "center";
        if (big) { ctx.textBaseline = "middle"; ctx.fillStyle = "#0b1017"; ctx.fillText(n.id, n.x, n.y - fs * .35); ctx.font = `600 ${fs * .78}px Pretendard, Malgun Gothic`; ctx.fillStyle = "rgba(11,16,23,.75)"; ctx.fillText(`${n.cnt}개`, n.x, n.y + fs * .7); }
        else { ctx.textBaseline = "top"; const max = opt.cut, t = n.id.length > max && !n.me && n !== G.hover ? n.id.slice(0, max - 1) + "…" : n.id, w = ctx.measureText(t).width;
          ctx.fillStyle = css("--bg") + "cc"; ctx.fillRect(n.x - w / 2 - 3 / s, n.y + r + 2 / s, w + 6 / s, fs + 4 / s);
          ctx.fillStyle = n.me || n === G.hover ? css("--ink") : css("--ink2"); ctx.fillText(t, n.x, n.y + r + 3 / s); }
      }
      ctx.globalAlpha = 1;
    };
  }
  function graph(el, opt) {
    const G = ForceGraph()(el).nodeId("id").d3VelocityDecay(.3).cooldownTicks(opt.ticks || 160);
    G.hiN = new Set(); G.hiL = new Set(); G.hover = null;
    G.nodeCanvasObject(painter(G, opt)).nodePointerAreaPaint((n, c, ctx) => { ctx.fillStyle = c; ctx.beginPath(); ctx.arc(n.x, n.y, opt.R(n) + 4, 0, 7); ctx.fill(); })
      .linkColor(l => G.hiL.has(l) ? l.up ? "rgba(232,162,58,.95)" : "rgba(94,195,238,.85)" : G.hiN.size ? "rgba(120,140,165,.06)" : l.up ? "rgba(232,162,58,.6)" : l.me ? "rgba(94,195,238,.4)" : "rgba(120,140,165,.2)")
      .linkWidth(l => l.v ? Math.max(1, Math.sqrt(l.v) * 1.1) : G.hiL.has(l) ? 1.5 : l.up ? 1.2 : .7)
      .linkDirectionalParticles(l => G.hiL.has(l) ? 2 : 0).linkDirectionalParticleWidth(2.3).linkDirectionalParticleSpeed(.006).linkDirectionalParticleColor(() => "#bfe9ff")
      .onNodeHover(n => { G.hover = n; G.hiN.clear(); G.hiL.clear();
        if (n) { G.hiN.add(n); G.graphData().links.forEach(l => { if (l.source === n || l.target === n) { G.hiL.add(l); G.hiN.add(l.source); G.hiN.add(l.target); } }); }
        el.style.cursor = n ? "pointer" : ""; });
    return G;
  }
  const lines = (on, me) => W.L.filter(on).map(l => ({ source: l.source, target: l.target, up: l.up, me: l.source === me || l.target === me }));
  const fit = (G, pad) => G.onEngineStop(() => { G.zoomToFit(400, pad); G.onEngineStop(() => {}); });

  /* ── 로컬 그래프(오른쪽, 크게) — 지금 글 + 이어진 글(상위 글 먼저, 링크 많은 순 30개). 홈에서는 분야 입구끼리 */
  function mini() {
    const el = $("wmini"); if (!W.D || !el.clientWidth || V.classList.contains("nr")) return;
    let nodes, links;
    if (!W.cur) {
      const hs = [...W.hubs, ...W.cards, ...["index", "index-대응"].map(x => W.byId.get(x)).filter(Boolean)], ids = new Set(hs.map(x => x.id));
      nodes = hs.map(x => ({ id: x.id, group: x.group, deg: x.deg, hub: 1 }));
      links = lines(l => ids.has(l.source) && ids.has(l.target));
    } else {
      const n = W.cur, nb = [...new Set([...n.ups, ...[...n.nb].sort((a, b) => b.deg - a.deg)])].slice(0, 30), ids = new Set([n.id, ...nb.map(x => x.id)]);
      nodes = [{ id: n.id, group: n.group, deg: n.deg, me: 1 }, ...nb.map(x => ({ id: x.id, group: x.group, deg: x.deg, pa: n.ups.includes(x) }))];
      links = lines(l => ids.has(l.source) && ids.has(l.target), n.id);
    }
    if (!W.mini) {
      W.mini = graph(el, { R: x => x.me ? 8 : x.hub ? 5 + Math.sqrt(x.deg) * .5 : 3.6 + Math.sqrt(x.deg) * .35, fs: 10, cut: 12, ticks: 140,
        label: (x, s, dim) => !dim && (x.me || x.hub || x.pa || x === W.mini.hover || (W.mini.hiN.has(x) && W.mini.hiN.size < 25) || s > 1.3 || W.mini.graphData().nodes.length <= 20) });
      W.mini.onNodeClick(x => open(x.id));
      W.mini.d3Force("charge").strength(-160); W.mini.d3Force("link").distance(60);
    }
    W.mini.width(el.clientWidth).height(el.clientHeight).backgroundColor(css("--bg"));
    W.mini.hiN.clear(); W.mini.hiL.clear(); W.mini.graphData({ nodes, links }); fit(W.mini, 14);
  }
  function redrawMini() { if (document.body.classList.contains("wiki-on")) mini(); }
  $("wgx").onclick = () => mapOpen();
  /* [AI에 넣기] — 위키를 ChatGPT · Claude · 기관 AI 의 참고 자료로(묶음 · 지시문 · 업데이트) */
  function aiOpen() {
    $("waiv").hidden = false;
    if (!$("wai-prompt").value) Promise.resolve(API.wiki_ai_prompt?.()).then(t => { $("wai-prompt").value = t || ""; });
    $("wai-pack").focus();
  }
  function aiClose() { $("waiv").hidden = true; $("wai").focus(); }
  $("wai").onclick = aiOpen;
  $("wai-x").onclick = aiClose;
  $("waiv").onclick = e => { if (e.target === $("waiv")) aiClose(); };
  $("wai-pack").onclick = async () => {
    const b = $("wai-pack"), m = $("wai-msg"); b.disabled = true; m.className = "msg"; m.textContent = "묶는 중…";
    const r = await API.wiki_ai_pack?.().catch(e => ({ ok: false, err: e.message }));
    b.disabled = false;
    if (!r?.ok) { m.className = "msg bad"; m.textContent = r?.err || "못 만들었습니다"; return; }
    m.className = "msg ok"; m.textContent = `파일 ${r.files.length}개 · ${r.pages}쪽 — 폴더를 열었습니다`;
    $("wai-files").innerHTML = r.files.map(f => `<span>${esc(f.name)}<em>${f.pages}쪽 · ${Math.round(f.chars / 1000)}천 자</em></span>`).join("");
  };
  $("wai-copy").onclick = async () => {
    const t = $("wai-prompt").value, m = $("wai-cmsg");
    let ok = await Promise.resolve(API.copy_text?.(t)).catch(() => false);
    if (!ok) { try { await navigator.clipboard.writeText(t); ok = true; } catch {} }
    if (!ok) { $("wai-prompt").select(); document.execCommand?.("copy"); ok = true; }
    m.className = "msg ok"; m.textContent = "복사했습니다 — 프로젝트 지침에 붙여 넣으세요";
  };
  $("wai-vault").onclick = () => API.wiki_open_vault?.();
  $("wai-howto").onclick = () => { aiClose(); const n = W.byId?.get("LLM 위키 사용법"); if (n) open(n.id); };
  document.addEventListener("keydown", e => { if (e.key === "Escape" && !$("waiv").hidden) { e.stopImmediatePropagation(); aiClose(); } }, true);
  document.addEventListener("click", e => { if (e.target.closest("[data-ai-open]")) aiOpen(); });
  $("wprint").onclick = () => window.print();          // 글 본문만(wiki.css @media print)
  $("wgraph").onclick = () => $("wmap").classList.contains("on") ? mapClose() : mapOpen();

  /* ── 그래프 크게(겹쳐 띄움) — 지금 글 둘레(2단계까지) → 분류 → 전체 지도(분류 동그라미) */
  const M = { mode: "", g: null, n: null };
  function mapOpen() {
    if (!W.D) return;
    $("wmap").classList.add("on");
    if (!W.map) {
      W.map = graph($("wmg"), { R: n => n.kind === "g" ? 10 + Math.sqrt(n.cnt) * 4.2 : n.me ? 11 : n.ghost ? 3 : 3.6 + Math.sqrt(n.deg) * .8, fs: 11.5, cut: 18,
        label: (n, s, dim) => !dim && (n.me || n === W.map.hover || (W.map.hiN.has(n) && W.map.hiN.size < 40) || (!n.ghost && (n.deg > 25 || s > 1.5)) || (M.mode === "note" && !n.ghost && M.few)) });   // 점이 많으면 이름은 굵직한 것만(겹쳐서)
      W.map.onNodeClick(n => n.kind === "g" ? mapGroup(n.id) : M.mode === "note" && n.id !== M.n ? mapNote(n.id) : (mapClose(), open(n.id)));
    }
    W.map.resumeAnimation?.();
    W.map.width(V.clientWidth).height(V.clientHeight).backgroundColor(css("--bg"));
    W.cur ? mapNote(W.cur.id) : mapAll();
  }
  function mapSet(d, charge, dist) {
    W.map.hiN.clear(); W.map.hiL.clear(); W.map.hover = null;
    W.map.graphData(d); W.map.d3Force("charge").strength(charge); W.map.d3Force("link").distance(dist); fit(W.map, 70);
    const g = M.g ? `<span>›</span><button data-m="g" ${M.mode === "group" ? 'aria-current="page"' : ""}>${esc(M.g)}</button>` : "";
    const n = M.mode === "note" ? `<span>›</span><button aria-current="page">${esc(M.n)}</button>` : "";
    $("wmcr").innerHTML = `<button data-m="all" ${M.mode === "map" ? 'aria-current="page"' : ""}>전체 지도</button>${g}${n}`;
  }
  function mapAll() {
    M.mode = "map"; M.g = M.n = null;
    const groups = [...new Set(W.D.nodes.map(n => n.group))], gm = new Map();
    W.D.links.forEach(l => { const a = W.byId.get(l.source).group, b = W.byId.get(l.target).group; if (a === b) return; const k = a < b ? a + "|" + b : b + "|" + a; gm.set(k, (gm.get(k) || 0) + 1); });
    mapSet({ nodes: groups.map(g => ({ id: g, kind: "g", cnt: W.D.nodes.filter(n => n.group === g).length })),
      links: [...gm].map(([k, v]) => { const [a, b] = k.split("|"); return { source: a, target: b, v }; }) }, -900, l => 140 - Math.min(60, l.v));
    $("wmtip").innerHTML = "<b>동그라미 = 분류</b>(크기 = 글 수) · <b>선 굵기 = 서로 링크 수</b> — 누르면 그 분류 안으로";
  }
  function mapGroup(g) {
    M.mode = "group"; M.g = g; M.n = null;
    const ins = W.D.nodes.filter(n => n.group === g), inSet = new Set(ins.map(n => n.id)), out = new Map();
    W.L.forEach(l => { const a = inSet.has(l.source), b = inSet.has(l.target); if (a !== b) { const o = a ? l.target : l.source; out.set(o, (out.get(o) || 0) + 1); } });
    const gh = [...out].sort((a, b) => b[1] - a[1]).slice(0, 18).map(([id]) => id), gs = new Set(gh);
    mapSet({ nodes: [...ins.map(n => ({ id: n.id, group: n.group, deg: n.deg })), ...gh.map(id => { const n = W.byId.get(id); return { id, group: n.group, deg: n.deg, ghost: true }; })],
      links: lines(l => (inSet.has(l.source) || gs.has(l.source)) && (inSet.has(l.target) || gs.has(l.target)) && (inSet.has(l.source) || inSet.has(l.target))) }, -60, 38);
    $("wmtip").innerHTML = `<b>${esc(g)}</b> 글 ${ins.length}개 · 흐린 점 = 다른 분류에서 많이 이어진 글 · 노란 선 = 상위 · 하위 글 — 점을 누르면 그 글을 읽습니다`;
  }
  function mapNote(id) {
    const n = W.byId.get(id); M.mode = "note"; M.n = id; M.g = n.group;
    const d1 = [...n.nb], s1 = new Set([id, ...d1.map(x => x.id)]);
    M.few = d1.length <= 35;
    const d2c = new Map(); d1.forEach(x => x.nb.forEach(y => { if (!s1.has(y.id)) d2c.set(y.id, (d2c.get(y.id) || 0) + 1); }));
    const d2 = [...d2c].sort((a, b) => b[1] - a[1]).slice(0, Math.max(0, 70 - d1.length)).map(([k]) => W.byId.get(k)), all = new Set([...s1, ...d2.map(x => x.id)]);
    mapSet({ nodes: [{ id, group: n.group, deg: n.deg, me: 1 }, ...d1.map(x => ({ id: x.id, group: x.group, deg: x.deg })), ...d2.map(x => ({ id: x.id, group: x.group, deg: x.deg, ghost: true }))],
      links: lines(l => all.has(l.source) && all.has(l.target) && (s1.has(l.source) || s1.has(l.target)), id) }, -180, 70);
    $("wmtip").innerHTML = `<b>${esc(id)}</b> — 바로 이어진 글 ${d1.length}개 · 흐린 점 = 한 단계 건너 ${d2.length}개 · 노란 선 = 상위 · 하위 글. 점을 누르면 그 글 둘레로, 가운데 글을 누르면 읽기`;
  }
  function mapClose() { $("wmap").classList.remove("on"); W.map?.pauseAnimation?.(); }
  $("wmx").onclick = mapClose;
  $("wmcr").onclick = e => { const b = e.target.closest("[data-m]"); if (!b) return; b.dataset.m === "all" ? mapAll() : mapGroup(M.g); };
  addEventListener("resize", () => {
    if (!document.body.classList.contains("wiki-on")) return;
    if ($("wmap").classList.contains("on")) W.map?.width(V.clientWidth).height(V.clientHeight);
    clearTimeout(W._rz); W._rz = setTimeout(redrawMini, 150);
  });

  /* ── 편집 — 원문(머리말 포함)을 그대로 고친다. 저장하면 서버 원본(NAS)에(src/wiki.rs save). [[ 를 치면 글 이름 자동완성,
     Ctrl+S 저장 · Esc 닫기 · Ctrl+P 미리보기. 그 사이 다른 곳(사람 · Hermes)에서 고쳤으면 막고 어느 쪽으로 할지 묻는다 */
  const today = () => { const d = new Date(); return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`; };
  const dirty = () => W.ed && $("wedt") && $("wedt").value !== W.ed.orig;
  function edClose(force) {
    if (!W.ed) return true;
    if (!force && dirty() && !confirm("고친 내용을 저장하지 않고 닫을까요?")) return false;
    W.ed = null; $("win2").classList.remove("wed-on");
    return true;
  }
  async function edOpen(n, fresh) {
    let r;
    if (fresh) r = { ok: true, path: fresh.path, text: fresh.text, sha: "", exists: false };
    else r = await API.wiki_note(n.path).catch(e => ({ ok: false, err: e.message }));
    if (!r?.ok) { toast(`<b style="color:var(--bad)">글을 못 읽었습니다</b> ${esc(r?.err || "")}`, 6000); return; }
    W.ed = { path: r.path, base: r.sha, orig: fresh ? "" : r.text, id: n?.id || r.path.split("/").pop().replace(/\.md$/, ""), split: load_("wed-split") === "1" };
    $("win2").className = "wdin wed-on";
    $("wcr").textContent = `편집 › ${r.path}`;
    $("win2").innerHTML = `<div class="wedh"><b>${fresh ? "새 글" : "편집"}</b><code>${esc(r.path)}</code><span class="st" id="wst"></span><span class="sp"></span>
        <button class="btn sm" id="wedpv" title="미리보기 (Ctrl+P)">미리보기</button>
        <button class="btn sm" id="wedx" title="닫기 (Esc)">닫기</button>
        <button class="btn sm pri" id="weds" title="저장 (Ctrl+S) — 서버 원본(NAS)에 바로">저장</button></div>
      <div id="wcf"></div>
      <div class="wedb" id="wedb"><textarea class="wedt" id="wedt" spellcheck="false" aria-label="글 원문"></textarea><div class="wedp wmd" id="wedp" hidden></div><div class="wac" id="wac" hidden></div></div>`;
    const t = $("wedt"); t.value = r.text; t.focus(); t.setSelectionRange(0, 0);
    edSplit(W.ed.split); edState();
    t.oninput = () => { edState(); edAc(); if (W.ed.split) edPreview(); };
    t.onkeydown = edKey; t.onclick = () => $("wac").hidden = true;
    $("wedx").onclick = () => { const id = W.ed?.id; if (edClose()) open(W.byId.has(id) ? id : (W.cur?.id || HOME), "nav"); };
    $("weds").onclick = () => edSave();
    $("wedpv").onclick = () => edSplit(!W.ed.split);
  }
  function edState(msg, cls) {
    const st = $("wst"); if (!st) return;
    st.className = "st" + (cls ? " " + cls : dirty() ? " dirty" : "");
    st.textContent = msg || (dirty() ? "● 고침 — 저장 안 함" : W.ed.base ? "" : "새 글");
  }
  function edSplit(on) {
    W.ed.split = on; store("wed-split", on ? "1" : undefined);
    $("wedb").classList.toggle("split", on); $("wedp").hidden = !on; $("wedpv").classList.toggle("on", on);
    if (on) edPreview();
  }
  function edPreview() {
    const txt = $("wedt").value, m = txt.match(/^---\n[\s\S]*?\n---\n/);
    const box = render({ body: m ? txt.slice(m[0].length) : txt });
    $("wedp").replaceChildren(...box.childNodes);
  }
  function edKey(e) {
    const ac = $("wac");
    if (!ac.hidden) {
      const bs = [...ac.querySelectorAll("button")], i = bs.findIndex(b => b.classList.contains("on"));
      if (e.key === "ArrowDown" || e.key === "ArrowUp") { e.preventDefault(); const j = (i + (e.key === "ArrowDown" ? 1 : -1) + bs.length) % bs.length; bs.forEach((b, k) => b.classList.toggle("on", k === j)); bs[j]?.scrollIntoView({ block: "nearest" }); return; }
      if (e.key === "Enter" || e.key === "Tab") { e.preventDefault(); edPick(bs[Math.max(0, i)]?.dataset.id); return; }
      if (e.key === "Escape") { e.preventDefault(); ac.hidden = true; return; }
    }
    const mod = e.ctrlKey || e.metaKey;
    if (mod && e.key.toLowerCase() === "s") { e.preventDefault(); edSave(); }
    else if (mod && e.key.toLowerCase() === "p") { e.preventDefault(); edSplit(!W.ed.split); }
    else if (e.key === "Escape") { e.preventDefault(); $("wedx").click(); }
    else if (e.key === "Tab") { e.preventDefault(); document.execCommand("insertText", false, "  "); }
  }
  /* [[ 자동완성 — 커서 앞에 닫히지 않은 [[ 가 있으면 그 뒤 글자로 글 · 별칭을 찾는다 */
  function edAc() {
    const t = $("wedt"), ac = $("wac"), pre = t.value.slice(0, t.selectionStart), m = pre.match(/\[\[([^\]\[\n|#]{0,40})$/);
    if (!m) { ac.hidden = true; return; }
    const q = m[1].toLowerCase().trim(), ws = q.split(/\s+/).filter(Boolean);
    const hit = W.D.nodes.map(n => { const a = n._t, b = n._a; if (!ws.every(w => a.includes(w) || b.includes(w))) return null;
      return [n, a.startsWith(q) ? 0 : a.includes(q) ? 1 : 2]; }).filter(Boolean).sort((x, y) => x[1] - y[1] || y[0].deg - x[0].deg).slice(0, 10);
    if (!hit.length) { ac.hidden = true; return; }
    ac.innerHTML = hit.map(([n], k) => `<button class="${k ? "" : "on"}" data-id="${esc(n.id)}"><i style="background:${col(n.group)}"></i>${esc(n.id)}<small>${esc(n.sub || "")}</small></button>`).join("");
    ac.onmousedown = e => { e.preventDefault(); const b = e.target.closest("button"); if (b) edPick(b.dataset.id); };
    const c = caret(t), box = $("wedb").getBoundingClientRect(), tr = t.getBoundingClientRect();
    ac.style.left = Math.min(tr.left - box.left + c.x, box.width - 260) + "px"; ac.style.top = (tr.top - box.top + c.y + 22) + "px";
    ac.hidden = false;
  }
  function edPick(id) {
    if (!id) return;
    const t = $("wedt"), pre = t.value.slice(0, t.selectionStart), m = pre.match(/\[\[([^\]\[\n|#]{0,40})$/); if (!m) return;
    t.setSelectionRange(t.selectionStart - m[1].length, t.selectionStart);
    const close = t.value.slice(t.selectionEnd, t.selectionEnd + 2) === "]]" ? "" : "]]";
    document.execCommand("insertText", false, id + close);           // 되돌리기(Ctrl+Z)가 되게
    $("wac").hidden = true; edState();
  }
  /* 커서 화면 자리 — 같은 글꼴의 숨은 거울 div 로 잰다 */
  function caret(t) {
    const d = document.createElement("div"), cs = getComputedStyle(t);
    for (const p of ["font", "lineHeight", "padding", "border", "boxSizing", "whiteSpace", "wordWrap", "letterSpacing", "tabSize"]) d.style[p] = cs[p];
    Object.assign(d.style, { position: "absolute", visibility: "hidden", whiteSpace: "pre-wrap", wordWrap: "break-word", width: t.clientWidth + "px", overflow: "hidden" });
    d.textContent = t.value.slice(0, t.selectionStart); const sp = document.createElement("span"); sp.textContent = "​"; d.appendChild(sp);
    document.body.appendChild(d); const x = sp.offsetLeft, y = sp.offsetTop - t.scrollTop; d.remove();
    return { x, y };
  }
  async function edSave(force) {
    if (!W.ed) return;
    let txt = $("wedt").value;
    if (/^---\n[\s\S]*?\nupdated:/m.test(txt)) txt = txt.replace(/^(---\n[\s\S]*?\n)updated:[^\n]*/, `$1updated: ${today()}`);   // 머리말 '고친 날'
    if (txt === W.ed.orig && !force) { edState("바뀐 것 없음"); return; }
    $("weds").disabled = true; edState("저장 중…");
    const r = await API.wiki_save(W.ed.path, force ?? W.ed.base, txt).catch(e => ({ ok: false, err: e.message }));
    $("weds").disabled = false;
    if (r?.conflict) { edConflict(r, txt); return; }
    if (!r?.ok) { edState("저장 실패", "dirty"); toast(`<b style="color:var(--bad)">저장 못 함</b> ${esc(r?.err || "")}`, 8000); return; }
    if ($("wedt").value !== txt) $("wedt").value = txt;
    W.ed.base = r.sha || W.ed.base; W.ed.orig = txt; $("wcf").innerHTML = "";
    edState(r.queued ? "이 PC 에 저장 — 서버에 닿으면 올림" : r.auto ? "관리자 저장 ✓" : r.requested ? "고치기 요청 보냄 ✓" : "저장함 ✓", r.queued ? "dirty" : "");
    toast(r.queued ? `<b style="color:var(--warn)">서버에 닿지 않아 이 PC 에만 저장</b> 연결되면 저절로 올라갑니다 — ${esc(r.err || "")}`
      : r.auto ? `<b>✓</b> 관리자 저장 — 1분 안에 원본(NAS) · git · GitHub 에 들어갑니다(검토 없음)`
      : r.requested ? `<b>✓</b> 고치기 요청을 보냈습니다 — 관리자가 승인하면 원본에 반영됩니다(그 전까지 다음 새 판에서는 원래 글로 보입니다)`
      : `<b>✓</b> 저장 — 서버 원본(NAS)에 올렸습니다`, r.requested ? 8000 : 5000);
    // 다시 읽어(링크 · 백링크 · 그래프가 새 글로) 글 보기로
    const id = W.ed.id, path = W.ed.path; W.ed = null; W.D = null; await load();
    const n = W.D?.nodes.find(x => x.path === path); open(n ? n.id : (W.byId?.has(id) ? id : HOME));
  }
  function edConflict(r, mine) {
    $("wcf").innerHTML = `<div class="wcf"><b>그 사이 다른 곳(다른 PC · AI)에서 이 글을 고쳤습니다.</b> 저장하지 않았습니다 — 오른쪽 미리보기가 지금 서버 원본입니다.
      <div class="row"><button class="btn sm" id="wcf-mine">내 글로 덮어쓰기</button><button class="btn sm" id="wcf-theirs">원본으로 다시 고치기(내 글 버림)</button><button class="btn sm" id="wcf-copy">내 글 복사</button></div></div>`;
    if (!W.ed.split) edSplit(true);
    $("wedp").replaceChildren(...render({ body: (r.text || "(서버에서 지워짐)").replace(/^---\n[\s\S]*?\n---\n/, "") }).childNodes);
    edState("충돌 — 어느 쪽으로 할지 고르세요", "dirty");
    $("wcf-mine").onclick = () => edSave(r.sha || "");
    $("wcf-theirs").onclick = () => { if (!confirm("내가 고친 내용을 버리고 서버 원본으로 다시 시작할까요?")) return; W.ed.base = r.sha || ""; W.ed.orig = r.text || ""; $("wedt").value = r.text || ""; $("wcf").innerHTML = ""; edPreview(); edState(); };
    $("wcf-copy").onclick = () => { navigator.clipboard?.writeText(mine); toast("내 글을 복사했습니다", 3000); };
  }
  /* 위키 관리자 — 로그인하면 고친 글이 검토 없이 원본 · git 에(서버 /api/wiki/admin, rust wiki.rs admin_*).
     처음 admin 은 임시 비밀번호라 새 비밀번호를 정해야 열쇠를 받는다 */
  const ADM = { login: "", must: false };
  function admShow() {
    const on = !!ADM.login && !ADM.must;
    $("wadm").classList.toggle("on", on); $("wadm-t").textContent = on ? `관리자 ${ADM.login}` : "관리자";
    $("wadm-l1").hidden = on; $("wadm-l2").hidden = on; $("wadm-l3").hidden = !ADM.must; $("wadm-l4").hidden = !ADM.must;
    $("wadm-go").hidden = on; $("wadm-out").hidden = !on;
    $("wadm-go").textContent = ADM.must ? "바꾸고 로그인" : "로그인";
    $("wadm-p").innerHTML = on ? `<b>관리자 ${esc(ADM.login)}</b>로 로그인돼 있습니다 — 고친 글은 검토 없이 1분 안에 원본(NAS) · git · GitHub 에 들어갑니다.`
      : ADM.must ? `임시 비밀번호입니다 — 새 비밀번호를 정해야 관리자로 쓸 수 있습니다.`
      : `관리자로 로그인하면 고친 글이 <b>검토 없이</b> 1분 안에 원본(NAS) · git · GitHub 에 들어갑니다. 로그인하지 않으면 고치기 요청으로 가서 관리자가 검토한 뒤 반영됩니다.`;
  }
  (async () => API.wiki_admin())().then(r => { ADM.login = r?.login || ""; admShow(); }).catch(() => {});   // 파이썬 판엔 없다 — 던져도 여기서 끝
  function admClose() { $("wadmv").hidden = true; $("wadm").focus(); }
  $("wadm").onclick = () => { $("wadmv").hidden = false; admShow(); (ADM.login && !ADM.must ? $("wadm-out") : ADM.must ? $("wadm-n1") : $("wadm-id")).focus(); };
  $("wadm-x").onclick = admClose;
  $("wadmv").onclick = e => { if (e.target === $("wadmv")) admClose(); };
  document.addEventListener("keydown", e => { if (e.key === "Escape" && !$("wadmv").hidden) { e.stopImmediatePropagation(); admClose(); } }, true);
  $("wadm-out").onclick = async () => { await API.wiki_admin_logout?.(); ADM.login = ""; ADM.must = false; $("wadm-pw").value = ""; admShow(); toast("관리자 로그아웃 — 이제 고친 글은 검토 뒤 반영됩니다", 4000); };
  $("wadm-f").onsubmit = async e => {
    e.preventDefault();
    const m = $("wadm-msg"), id = $("wadm-id").value.trim(), pw = $("wadm-pw").value;
    m.className = "msg"; m.textContent = "";
    if (!id || !pw) { m.textContent = "아이디와 비밀번호를 넣어 주세요"; return; }
    let r;
    $("wadm-go").disabled = true;
    if (ADM.must) {
      const n1 = $("wadm-n1").value;
      if (n1.length < 8) { m.textContent = "새 비밀번호는 8자 이상"; $("wadm-go").disabled = false; return $("wadm-n1").focus(); }
      if (n1 !== $("wadm-n2").value) { m.textContent = "두 번 넣은 새 비밀번호가 다릅니다"; $("wadm-go").disabled = false; return $("wadm-n2").focus(); }
      r = await API.wiki_admin_passwd?.(id, pw, n1).catch(e => ({ ok: false, err: e.message }));
    } else r = await API.wiki_admin_login?.(id, pw).catch(e => ({ ok: false, err: e.message }));
    $("wadm-go").disabled = false;
    if (!r?.ok) { m.textContent = r?.err || "로그인하지 못했습니다"; return; }
    ADM.login = r.login || id; ADM.must = !!r.must_change;
    for (const k of ["wadm-n1", "wadm-n2"]) $(k).value = "";
    if (ADM.must) { $("wadm-l3").hidden = false; admShow(); m.textContent = ""; return $("wadm-n1").focus(); }
    $("wadm-pw").value = ""; admShow(); admClose();
    toast(`<b>✓</b> 관리자 ${esc(ADM.login)} — 이제 고친 글은 검토 없이 원본 · git 에 들어갑니다`, 5000);
  };

  /* ── AI 편집 — 고칠 내용을 말로 적으면 서버 AI 가 위키에서 근거 글을 찾아(RAG) 고친 안을 쓴다(src/wiki.rs ai_edit → server/wiki_ai.py).
     안만 받는다 — 바뀐 곳을 나란히 보고, 고른 글만 wiki_save(관리자면 검토 없이, 아니면 고치기 요청)로. 파이썬 판 · 옛 서버엔 없다 → 단추가 안 보임 */
  const AS = { edits: [], busy: false };
  (async () => API.wiki_ai_ready())().then(r => { $("wasb").hidden = !r?.ok; AS.model = r?.model; }).catch(() => {});
  function asClose() { if (AS.busy) return; $("wasv").hidden = true; $("wasb").focus(); }
  function asWho() {
    $("was-who").innerHTML = ADM.login && !ADM.must ? `<b>관리자 ${esc(ADM.login)}</b> — 저장하면 검토 없이 1분 안에 원본(NAS) · git · GitHub 에 들어갑니다.`
      : `관리자 로그인 전이라 저장하면 <b>고치기 요청</b>으로 가서 관리자가 검토한 뒤 반영됩니다.`;
  }
  function asOpen() {
    if (W.ed && dirty()) { toast("편집 중인 글을 먼저 저장하거나 닫아 주세요", 4000); return; }
    $("wasv").hidden = false; $("was-ask").hidden = false; $("was-res").hidden = true; $("was-msg").textContent = ""; asWho();
    const c = W.cur && W.cur.path; $("was-fl").hidden = !c;
    if (c) $("was-ft").textContent = `지금 보는 글 「${W.cur.id}」을 중심으로`;
    $("was-q").focus();
  }
  $("wasb").onclick = asOpen; $("was-x").onclick = asClose;
  $("wasv").onclick = e => { if (e.target === $("wasv")) asClose(); };
  document.addEventListener("keydown", e => { if (e.key === "Escape" && !$("wasv").hidden) { e.stopImmediatePropagation(); asClose(); } }, true);
  $("was-q").onkeydown = e => { if ((e.ctrlKey || e.metaKey) && e.key === "Enter") $("was-go").click(); };
  $("was-back").onclick = () => { $("was-res").hidden = true; $("was-ask").hidden = false; $("was-q").focus(); };
  $("was-go").onclick = async () => {
    const q = $("was-q").value.trim(), m = $("was-msg");
    if (q.length < 4) { m.className = "msg"; m.textContent = "고치고 싶은 내용을 조금 더 적어 주세요"; return; }
    AS.busy = true; $("was-go").disabled = true; m.className = "msg";
    const t0 = Date.now(), tick = setInterval(() => { m.textContent = `근거 글을 찾아 읽고 고쳐 쓰는 중… ${Math.round((Date.now() - t0) / 1000)}초 (보통 30초~2분)`; }, 1000);
    m.textContent = "근거 글을 찾아 읽고 고쳐 쓰는 중…";
    const r = await Promise.resolve(API.wiki_ai_edit(q, $("was-focus").checked && W.cur ? W.cur.path : "")).catch(e => ({ ok: false, err: e.message }));
    clearInterval(tick); AS.busy = false; $("was-go").disabled = false;
    if (!r?.ok) { m.className = "msg bad"; m.textContent = r?.err || "AI 편집에 실패했습니다"; return; }
    m.textContent = ""; asShow(r);
  };
  /* 줄 단위 diff → 나란히 칸. 앞뒤 같은 줄을 먼저 덜고 가운데만 LCS, 같은 줄이 길게 이어지면 접는다 */
  function lineDiff(a, b) {
    let pre = 0; while (pre < a.length && pre < b.length && a[pre] === b[pre]) pre++;
    let suf = 0; while (suf < a.length - pre && suf < b.length - pre && a[a.length - 1 - suf] === b[b.length - 1 - suf]) suf++;
    const x = a.slice(pre, a.length - suf), y = b.slice(pre, b.length - suf), ops = [];
    for (let i = 0; i < pre; i++) ops.push(["=", a[i], a[i]]);
    if (x.length * y.length > 4e6) { x.forEach(l => ops.push(["-", l])); y.forEach(l => ops.push(["+", l])); }
    else {
      const n = x.length, m = y.length, L = Array.from({ length: n + 1 }, () => new Uint16Array(m + 1));
      for (let i = n - 1; i >= 0; i--) for (let j = m - 1; j >= 0; j--) L[i][j] = x[i] === y[j] ? L[i + 1][j + 1] + 1 : Math.max(L[i + 1][j], L[i][j + 1]);
      let i = 0, j = 0;
      while (i < n && j < m) { if (x[i] === y[j]) { ops.push(["=", x[i], y[j]]); i++; j++; } else if (L[i + 1][j] >= L[i][j + 1]) ops.push(["-", x[i++]]); else ops.push(["+", y[j++]]); }
      while (i < n) ops.push(["-", x[i++]]); while (j < m) ops.push(["+", y[j++]]);
    }
    for (let i = a.length - suf; i < a.length; i++) ops.push(["=", a[i], a[i]]);
    const rows = []; let dl = [], ad = [];
    const flush = () => { for (let k = 0; k < Math.max(dl.length, ad.length); k++) rows.push({ l: dl[k], r: ad[k] }); dl = []; ad = []; };
    for (const o of ops) { if (o[0] === "-") dl.push(o[1]); else if (o[0] === "+") ad.push(o[1]); else { flush(); rows.push({ l: o[1], r: o[2], same: true }); } }
    flush(); return rows;
  }
  function diffHtml(oldT, newT) {
    const rows = lineDiff(oldT.split("\n"), newT.split("\n")), out = [], CTX = 2;
    if (!rows.some(r => !r.same)) return `<div class="none">바뀐 곳이 없습니다</div>`;
    const cell = (cls, t) => `<div class="${cls}">${t == null ? "" : esc(t) || "&nbsp;"}</div>`;
    for (let i = 0; i < rows.length; i++) {
      const r = rows[i];
      if (r.same) {
        let j = i; while (j < rows.length && rows[j].same) j++;
        const run = j - i, head = i === 0 ? 0 : CTX, tail = j === rows.length ? 0 : CTX;
        if (run > head + tail + 1) {
          for (let k = i; k < i + head; k++) out.push(cell("", rows[k].l), cell("", rows[k].r));
          out.push(`<div class="gap">… 같은 ${run - head - tail}줄 …</div>`);
          for (let k = j - tail; k < j; k++) out.push(cell("", rows[k].l), cell("", rows[k].r));
        } else for (let k = i; k < j; k++) out.push(cell("", rows[k].l), cell("", rows[k].r));
        i = j - 1;
      } else out.push(cell(r.l != null ? "del" : "", r.l), cell(r.r != null ? "add" : "", r.r));
    }
    return out.join("");
  }
  function asShow(r) {
    AS.edits = (r.edits || []).map(e => ({ ...e, cur: e.text, on: true, done: false }));
    $("was-ask").hidden = true; $("was-res").hidden = false; $("was-smsg").textContent = "";
    const src = r.sources || [];
    $("was-src").innerHTML = `<b>근거로 읽은 글 ${src.length}개</b>` + src.map(s => `<button data-id="${esc(s.id)}" title="${esc(s.path)}${s.summary ? " — " + esc(s.summary) : ""}">${esc(s.id)}</button>`).join("")
      + (r.usage?.sec ? `<span>· ${r.usage.sec}초${r.usage.model && r.usage.model !== "cmd" ? " · " + esc(r.usage.model) : ""}</span>` : "");
    $("was-src").onclick = e => { const b = e.target.closest("button"); if (b && W.byId?.has(b.dataset.id)) { asClose(); open(b.dataset.id); } };
    $("was-note").hidden = !r.note; $("was-note").textContent = r.note || "";
    $("was-warn").innerHTML = (r.warnings || []).length ? `<div class="was-warn">${(r.warnings).map(w => "⚠ " + esc(w)).join("<br>")}</div>` : "";
    $("was-edits").innerHTML = AS.edits.length ? AS.edits.map((e, i) => `<div class="was-ed" data-i="${i}">
        <div class="was-eh"><label><input type="checkbox" class="was-on" checked> <b>${esc(e.path.split("/").pop().replace(/\.md$/, ""))}</b></label><code>${esc(e.path)}</code>${e.new ? `<span class="tag">새 글</span>` : ""}<span class="sp"></span><span class="st"></span>
          <button class="btn sm was-hand">직접 손보기</button></div>
        ${e.why ? `<div class="was-why">${esc(e.why)}</div>` : ""}
        <div class="was-df"></div></div>`).join("")
      : `<div class="was-note">고친 글이 없습니다 — 위 설명을 보고 요청을 바꿔 다시 해 보세요.</div>`;
    AS.edits.forEach((e, i) => asDraw(i));
    $("was-save").hidden = !AS.edits.length; asCount();
    for (const card of $("was-edits").querySelectorAll(".was-ed")) {
      const i = +card.dataset.i, e = AS.edits[i];
      card.querySelector(".was-on").onchange = ev => { e.on = ev.target.checked; asCount(); };
      card.querySelector(".was-hand").onclick = () => {
        let t = card.querySelector(".was-t");
        if (t) { t.remove(); return; }
        t = document.createElement("textarea"); t.className = "was-t"; t.spellcheck = false; t.value = e.cur; card.appendChild(t);
        t.oninput = () => { e.cur = t.value; clearTimeout(e._d); e._d = setTimeout(() => asDraw(i), 200); };
      };
    }
  }
  function asDraw(i) { const e = AS.edits[i], c = $("was-edits").querySelector(`.was-ed[data-i="${i}"] .was-df`); if (c) c.innerHTML = diffHtml(e.old, e.cur); }
  function asCount() { const n = AS.edits.filter(e => e.on && !e.done).length; $("was-save").disabled = !n; $("was-save").textContent = n ? `선택한 ${n}개 글 저장` : "저장할 글 없음"; }
  $("was-save").onclick = async () => {
    const todo = AS.edits.map((e, i) => [e, i]).filter(([e]) => e.on && !e.done);
    if (!todo.length) return;
    if (todo.some(([e]) => !e.cur.trim())) { toast("빈 글은 저장할 수 없습니다", 4000); return; }
    $("was-save").disabled = true; AS.busy = true; let ok = 0;
    for (const [e, i] of todo) {
      const st = $("was-edits").querySelector(`.was-ed[data-i="${i}"] .st`); st.className = "st"; st.textContent = "저장 중…";
      const r = await Promise.resolve(API.wiki_save(e.path, e.sha, e.cur)).catch(x => ({ ok: false, err: x.message }));
      if (r?.conflict) { st.className = "st bad"; st.textContent = "그 사이 다른 곳에서 고쳐졌습니다 — 저장 안 함(다시 요청해 주세요)"; }
      else if (!r?.ok) { st.className = "st bad"; st.textContent = "저장 실패 — " + (r?.err || ""); }
      else { ok++; e.done = true; st.className = "st ok"; st.textContent = r.queued ? "이 PC 에 저장 — 서버에 닿으면 올림" : r.auto ? "관리자 저장 ✓ (1분 안에 반영)" : r.requested ? "고치기 요청 보냄 ✓" : "저장함 ✓"; }
    }
    AS.busy = false; asCount();
    $("was-smsg").className = "msg" + (ok === todo.length ? "" : " bad");
    $("was-smsg").textContent = ok === todo.length ? `${ok}개 저장했습니다` : `${ok}/${todo.length}개 저장 — 안 된 글은 위 줄을 보세요`;
    if (ok) { toast(ADM.login && !ADM.must ? `<b>✓</b> AI 편집 ${ok}개 — 관리자 저장, 1분 안에 원본 · git 에 들어갑니다` : `<b>✓</b> AI 편집 ${ok}개 — 고치기 요청을 보냈습니다. 관리자가 승인하면 반영됩니다`, 6000); W.D = null; await load(); if (W.cur && W.byId?.has(W.cur.id)) open(W.cur.id, "nav"); }
  };
  $("wedit").onclick = () => W.cur && !W.ed && edOpen(W.cur);
  /* 새 글 — 지금 글 폴더에 이름만 받아 머리말 틀로 */
  $("wnew").onclick = () => {
    if (W.ed && !edClose()) return;
    const dir = W.cur ? W.cur.path.split("/").slice(0, -1).join("/") : "";
    $("win2").className = "wdin"; $("wcr").textContent = "새 글"; $("wedit").hidden = true;
    $("win2").innerHTML = `<h1 class="wtt">새 글</h1><div class="hint">폴더/이름 — 폴더는 지금 글과 같은 곳이 미리 들어 있습니다. 이름이 곧 [[링크]] 이름입니다.</div>
      <div class="wnewd"><input id="wnewn" value="${esc(dir ? dir + "/" : "")}" placeholder="대응/풍수해/기준/새 글 이름" spellcheck="false"><button class="btn pri" id="wnewok">만들기</button></div>`;
    const inp = $("wnewn"); inp.focus(); inp.setSelectionRange(inp.value.length, inp.value.length);
    const go = () => {
      let p = inp.value.trim().replace(/\\/g, "/").replace(/^\/+|\/+$/g, "").replace(/\.md$/i, "");
      const name = p.split("/").pop();
      if (!name || /[\[\]#^|:*?"<>]/.test(p) || p.split("/").some(x => !x || x === "." || x === ".." || x.startsWith("."))) { toast("이름이 잘못됐습니다 — 폴더/이름, [ ] # ^ | : * ? \" < > 은 못 씀", 5000); return; }
      if (W.byId.has(name)) { toast(`'${esc(name)}' 글이 이미 있습니다 — 다른 이름으로`, 5000); return; }
      edOpen({ id: name }, { path: p + ".md", text: `---\ntags: []\nsummary: \nupdated: ${today()}\n---\n\n# ${name}\n\n` });
      const t = $("wedt"); if (t) { t.setSelectionRange(t.value.length, t.value.length); }
    };
    $("wnewok").onclick = go; inp.onkeydown = e => { if (e.key === "Enter") go(); if (e.key === "Escape") open(W.cur?.id || HOME); };
  };
  /* 진짜 옵시디언으로 — 이 PC 사본(또는 원본 폴더)을 볼트로. 고친 것은 30초 안에 서버로(src/wiki.rs start) */
  $("wobs").onclick = async () => {
    const r = await API.wiki_obsidian(W.cur?.path || "").catch(e => ({ ok: false, err: e.message }));
    if (!r?.ok) noticeBox("옵시디언으로 열기", r?.err || "못 열었습니다");
    else toast(`<b>옵시디언</b>에서 엽니다 — 거기서 고친 글은 30초 안에 서버 원본으로 올라갑니다(지우기 · 이름 바꾸기는 안 올라감)`, 6000);
  };
  /* 다른 화면(상황판단회의 작성 도우미 등)에서 위키 글로 — 이름 · 별칭이 맞는 첫 글을 열고, 없으면 q 로 찾기 */
  window.wikiFind = async (names, q) => {
    await enter();
    if (!W.D) return;
    const ls = (names || []).map(x => x.toLowerCase());
    const n = ls.map(l => W.D.nodes.find(x => x._t === l) || W.D.nodes.find(x => x.aliases.some(a => a.toLowerCase() === l))).find(Boolean)
      || ls.map(l => W.D.nodes.find(x => x._t.includes(l))).find(Boolean);
    if (n) open(n.id); else searchFor(q || names?.[0] || "");
  };
  /* ── 볼트 고르기(왼쪽 아래) · 위키 설정 창 — Rust 판(wiki_settings · wiki_set_vault · wiki_pull). 파이썬 판엔 없어 감춘다 */
  const VT = { s: null };
  const 풀글 = lp => !lp ? "아직 받은 적 없음" : lp.ok ? `${lp.at} · ${lp.changed ? "새 글을 받았습니다" : "최신"}` : `${lp.at} · 실패 — ${lp.err}`;
  async function vRead() {
    try { VT.s = await API.wiki_settings(); } catch { VT.s = null; }
    if (!VT.s || VT.s.err || !("src" in VT.s)) { $("wvault").hidden = true; return null; }
    $("wvault").hidden = false;
    $("wvn").textContent = VT.s.src === "server" ? "서버 사본" : VT.s.name;
    $("wvb").title = VT.s.src === "server" ? "서버에서 받은 사본을 읽는 중 — 눌러서 볼트 바꾸기" : `${VT.s.dir}${VT.s.git ? " · git 사본(5분마다 받기)" : ""} — 눌러서 볼트 바꾸기`;
    return VT.s;
  }
  async function vSwitch(src, dir) {
    const r = await API.wiki_set_vault(src, dir || "").catch(e => ({ err: e.message }));
    if (r?.err) { toast?.(`<b style="color:var(--bad)">볼트를 못 바꿨습니다</b> ${esc(r.err)}`, 6000); return false; }
    VT.s = r; await vRead(); W.D = null; await load();
    toast?.(`<b>✓</b> ${esc(src === "server" ? "서버 사본" : r.name)} 볼트를 엽니다`, 3500);
    return true;
  }
  async function vPick() {
    const f = await API.pick_folder?.(VT.s?.dir || "").catch(() => null);
    if (!f) return;
    const c = await API.wiki_dir_check(f).catch(() => null);
    if (c && !c.ok && !K_ask(`${c.path}\n${c.why}${c.warn ? "\n⚠ " + c.warn : ""}\n\n그래도 이 폴더를 볼트로 열까요?`)) return;
    await vSwitch("folder", f);
  }
  const K_ask = m => (window.KIT?.ask ? window.KIT.ask(m) : confirm(m));
  function vMenuClose() { $("wvm").hidden = true; $("wvb").setAttribute("aria-expanded", "false"); }
  async function vMenu() {
    if (!$("wvm").hidden) { vMenuClose(); return; }
    const s = await vRead(); if (!s) return;
    const fold = s.vaults.map(v => {
      const on = s.src === "folder" && v.dir === s.dir;
      return `<button class="wvi${v.ok ? "" : " bad"}" role="menuitem" data-dir="${esc(v.dir)}"><b>${on ? "✓" : ""}</b><div>${esc(v.name)}<small>${v.ok ? esc(v.dir) + (v.git ? " · git" : "") : "폴더 없음 — " + esc(v.dir)}</small></div>${on ? "" : `<span class="wvx" role="button" title="목록에서 빼기(폴더는 그대로)" data-forget="${esc(v.dir)}">✕</span>`}</button>`;
    }).join("");
    $("wvm").innerHTML = fold
      + `<button class="wvi" role="menuitem" data-src="server"><b>${s.src === "server" ? "✓" : ""}</b><div>서버 사본<small>기상 서버에서 받은 판${s.local?.at ? " · " + esc(판글(s.local.at)) : ""}</small></div></button>`
      + `<hr><button class="wvi" role="menuitem" data-act="pick"><b>＋</b><div>다른 폴더를 볼트로 열기…</div></button>`
      + `<button class="wvi" role="menuitem" data-act="set"><b>⚙</b><div>위키 설정</div></button>`;
    $("wvm").hidden = false; $("wvb").setAttribute("aria-expanded", "true");
    $("wvm").querySelector(".wvi")?.focus();
  }
  $("wvb").onclick = vMenu;
  $("wvm").onclick = async e => {
    const x = e.target.closest("[data-forget]");
    if (x) { e.stopPropagation(); const r = await API.wiki_forget_vault(x.dataset.forget).catch(er => ({ err: er.message })); if (r?.err) toast?.(esc(r.err), 4000); vMenuClose(); vMenu(); return; }
    const b = e.target.closest(".wvi"); if (!b) return;
    vMenuClose();
    if (b.dataset.act === "pick") return vPick();
    if (b.dataset.act === "set") return setOpen();
    if (b.dataset.src === "server") { if (VT.s?.src !== "server") vSwitch("server"); return; }
    if (b.dataset.dir && !(VT.s?.src === "folder" && b.dataset.dir === VT.s.dir)) vSwitch("folder", b.dataset.dir);
  };
  document.addEventListener("click", e => { if (!$("wvm").hidden && !e.target.closest("#wvault")) vMenuClose(); });
  $("wvm").onkeydown = e => {
    const its = [...$("wvm").querySelectorAll(".wvi")], i = its.indexOf(document.activeElement);
    if (e.key === "ArrowDown" || e.key === "ArrowUp") { e.preventDefault(); its[(i + (e.key === "ArrowDown" ? 1 : -1) + its.length) % its.length]?.focus(); }
    if (e.key === "Escape") { e.stopPropagation(); vMenuClose(); $("wvb").focus(); }
  };

  /* 위키 설정 창 */
  const setSrc = v => $("wset-src").querySelectorAll("span").forEach(x => { x.classList.toggle("on", x.dataset.v === v); x.setAttribute("aria-checked", x.dataset.v === v); });
  const setSrcNow = () => $("wset-src").querySelector(".on")?.dataset.v || "folder";
  async function setCheck() {
    const m = $("wset-chk");
    if (setSrcNow() !== "folder") { m.textContent = ""; return; }
    const c = await API.wiki_dir_check($("wset-dir").value).catch(e => ({ ok: false, why: e.message }));
    m.className = "msg " + (c.ok ? "ok" : "bad"); m.textContent = `${c.why}${c.warn ? "\n⚠ " + c.warn : ""}`;
  }
  async function setOpen() {
    const s = await vRead(); if (!s) return;
    setSrc(s.src); $("wset-dir").value = s.dir; $("wset-dirr").hidden = false;
    $("wset-msg").textContent = ""; $("wset-pullst").className = "msg";
    $("wset-pullst").textContent = s.src === "server" ? `서버 판 ${s.local?.at ? 판글(s.local.at) : "없음"} · 5분마다 확인` : s.git ? 풀글(s.last_pull) : "git 사본이 아니라 스스로 받지 않습니다";
    $("wsetv").hidden = false; setCheck(); $("wset-dir").focus();
  }
  function setClose() { $("wsetv").hidden = true; $("wset").focus(); }
  $("wset").onclick = setOpen;
  $("wset-x").onclick = setClose;
  $("wsetv").onclick = e => { if (e.target === $("wsetv")) setClose(); };
  document.addEventListener("keydown", e => { if (e.key === "Escape" && !$("wsetv").hidden) { e.stopImmediatePropagation(); setClose(); } }, true);
  $("wset-src").onclick = e => { const s = e.target.closest("span[data-v]"); if (s) { setSrc(s.dataset.v); setCheck(); } };
  $("wset-dir").oninput = () => { clearTimeout(VT.t); VT.t = setTimeout(setCheck, 300); };
  $("wset-pick").onclick = async () => { const f = await API.pick_folder?.($("wset-dir").value).catch(() => null); if (f) { $("wset-dir").value = f; setSrc("folder"); setCheck(); } };
  $("wset-pull").onclick = async () => {
    const b = $("wset-pull"), m = $("wset-pullst");
    b.disabled = true; m.className = "msg"; m.textContent = "받는 중…";
    const r = await API.wiki_pull().catch(e => ({ ok: false, err: e.message }));
    b.disabled = false;
    m.className = "msg " + (r.ok ? "ok" : "bad");
    m.textContent = r.ok ? (r.changed ? "새 글을 받았습니다" : "이미 최신입니다") : `받지 못했습니다 — ${r.err}`;
    if (r.ok && r.changed) { W.D = null; await load(); }
  };
  $("wset-save").onclick = async () => {
    const src = setSrcNow(), dir = $("wset-dir").value.trim();
    $("wset-msg").className = "msg"; $("wset-msg").textContent = "바꾸는 중…";
    if (await vSwitch(src, dir)) setClose();
    else { $("wset-msg").className = "msg bad"; $("wset-msg").textContent = "못 바꿨습니다 — 폴더를 확인하세요"; }
  };
  vRead();

  /* 백그라운드에서 새 판을 받았거나 고친 글을 올렸으면 — 보고 있는 글을 다시 읽는다(편집 중이면 그대로) */
  window.addEventListener("wiki-changed", async () => {
    if (!W.D || W.ed) return;
    const cur = W.at; W.D = null;
    if (!document.body.classList.contains("wiki-on")) return;   // 다음에 들어올 때 읽는다
    await load(); if (cur && cur !== HOME && W.byId?.has(cur)) open(cur, "nav");
  });
})();
