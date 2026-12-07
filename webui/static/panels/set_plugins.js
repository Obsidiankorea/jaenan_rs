"use strict";
/* 설정 › 기능(플러그인) — 켜고 끄기 · ▲▼ 차례 · 옆 단추(부속) · 플러그인 파일 · 바깥 프로그램. 옛 전체설정 [기능(플러그인)].
   [저장] 전까지는 이 화면에서만 바뀐다(옛 창의 [확인] 과 같다). 파이썬 set_plugins.py */
PANELS.set_plugins = {
  title: "기능(플러그인)", group: "설정", order: 40,
  async render(el, call) {
    const K = window.KIT, d = await call("읽기");
    const S = { order: d.order, rows: Object.fromEntries(d.rows.map(r => [r.key, r])), files: d.files, custom: d.custom, edit: null };
    const q = s => el.querySelector(s);
    el.innerHTML = K.card("기능 켜고 끄기", "끄면 런처에서 그 줄을 감춘다(설정 · 자료는 그대로)", `<div id="p-rows"></div>
        <div class="hint">옆 단추: 켜진 것(파랑)만 런처 줄에 보입니다. '독립' 은 그 기능과 따로 도는 것(예: 긴급보고서 옆 [움짤] — 긴급보고서 보고서와 상관없이 그림 한 장).</div>`)
      + K.card("플러그인 파일 (파이썬)", "", `<div class="hint">기능 파일(.py)이나 그런 파일이 든 폴더를 고르면 런처에 줄로 붙습니다 — 저장하면 바로 읽습니다.
          규약: plugin_api.py · docs/플러그인.md (plugin_api.기능 을 이어받은 클래스 하나 = 줄 하나)</div><div id="p-files"></div>
        <div class="row2"><button class="btn" id="p-addf">+ 파일</button><button class="btn" id="p-addd">+ 폴더</button></div>`)
      + K.card("바깥 프로그램", "", `<div class="hint">다른 프로그램(.py · .bat · .exe · 폴더)을 런처에 한 줄로 더합니다 — [▶ 실행]으로 따로 띄웁니다.
          경로는 이 프로그램 폴더 기준 상대경로로 적어 두면 PC 가 바뀌어도 그대로입니다.</div><div id="p-cus"></div><div id="p-edit"></div>
        <div class="row2"><button class="btn" id="p-addc">+ 프로그램 추가</button></div>`)
      + `<div class="row2"><span class="msg" id="p-msg"></span><span style="flex:1"></span><button class="btn pri" id="p-save">저장</button></div>`;
    K.bind(el);

    const drawRows = () => {
      const top = S.order.filter(k => S.rows[k]?.top);
      q("#p-rows").innerHTML = S.order.filter(k => S.rows[k]).map(k => {
        const r = S.rows[k], i = top.indexOf(k);
        const mv = r.top ? `<button class="ic" data-mv="${esc(k)}" data-d="-1" ${i > 0 ? "" : "disabled"} title="위로" aria-label="${esc(r.name)} 위로">▲</button><button class="ic" data-mv="${esc(k)}" data-d="1" ${i < top.length - 1 ? "" : "disabled"} title="아래로" aria-label="${esc(r.name)} 아래로">▼</button>`
          : `<span class="hint" style="width:64px;text-align:center">아래</span>`;
        const parts = r.parts.length ? `<div class="row2" style="padding-left:70px;gap:6px"><span class="hint">옆 단추</span><div class="tg">${r.parts.map(p => `<span data-part="${esc(k)}.${esc(p.key)}" class="${p.on ? "on" : ""}" role="checkbox" aria-checked="${p.on}" tabindex="0"
            title="${esc(p.desc)}&#10;${p.alone ? "독립 — 이 기능과 따로 동작" : "이 기능에 딸린 것"}&#10;켜진 것 = 런처에 보임">${esc(p.label)}${p.alone ? " ·독립" : ""}</span>`).join("")}</div></div>` : "";
        return `<div class="row2"><span style="display:flex;width:64px">${mv}</span>${K.sw(r.on, `data-on="${esc(k)}"`, r.name)}
          <div class="lab"><b>${esc(r.icon || "")} ${esc(r.name)}</b><small>${esc(r.desc)}${r.more ? `   (${esc(r.more)})` : ""}</small></div></div>${parts}`;
      }).join("");
    };
    const drawFiles = () => {
      q("#p-files").innerHTML = S.files.length ? S.files.map((f, i) => `<div class="row2"><span style="width:44%;overflow:hidden;text-overflow:ellipsis;white-space:nowrap" title="${esc(f.path)}">📄 ${esc(f.path)}</span>
          <span class="msg ${f.state?.kind || ""}" style="flex:1">${esc((f.state?.text || "").slice(0, 80))}</span><button class="btn" data-delf="${i}">빼기</button></div>`).join("")
        : `<div class="hint">(아직 없음)</div>`;
    };
    const drawCus = () => {
      q("#p-cus").innerHTML = S.custom.length ? S.custom.map((c, i) => `<div class="row2">${K.sw(c.on !== false, `data-con="${i}"`, c.name)}
          <b style="width:150px;overflow:hidden;text-overflow:ellipsis;white-space:nowrap">${esc(c.emoji || "🧩")} ${esc(c.name)}</b>
          <span class="msg ${c.look?.ok === false ? "bad" : ""}" style="flex:1">${esc((c.look?.text || "").slice(0, 60))}</span>
          <button class="btn" data-edc="${i}">고치기</button><button class="ic" data-upc="${i}" title="위로" aria-label="${esc(c.name)} 위로">↑</button><button class="btn" data-delc="${i}">빼기</button></div>`).join("")
        : `<div class="hint">(아직 없음)</div>`;
    };
    drawRows(); drawFiles(); drawCus();

    // 바깥 프로그램 한 줄 고치기 — 이름 · 아이콘(이모지) · 경로(파일/폴더) · 인자 · 콘솔 창
    const edit = async i => {
      const it = i == null ? await call("새항목") : { ...S.custom[i] };
      S.edit = { i, it };
      q("#p-edit").innerHTML = `<div class="card2" style="background:var(--panel2)"><h3>추가 기능 ${i == null ? "더하기" : "고치기"}</h3>
        <div class="fld"><label for="e-name">이름</label><input class="in2" id="e-name" value="${esc(it.name || "")}"></div>
        <div class="fld"><label for="e-emoji">아이콘(이모지)</label><input class="in2" id="e-emoji" value="${esc(it.emoji || "")}" style="width:80px"></div>
        <div class="fld"><label for="e-path">경로</label><div class="row2"><input class="in2" id="e-path" value="${esc(it.path || "")}" style="flex:1" spellcheck="false"><button class="btn" id="e-file">파일</button><button class="btn" id="e-dir">폴더</button></div></div>
        <div class="fld"><label for="e-args">인자</label><input class="in2" id="e-args" value="${esc(it.args || "")}" spellcheck="false"></div>
        <div class="row2"><div class="lab"><b>콘솔 창 보이기</b><small>글자만 찍는 프로그램</small></div>${K.sw(!!it.console, 'id="e-con"', "콘솔 창 보이기")}</div>
        <span class="msg" id="e-msg" style="white-space:pre-line"></span>
        <div class="row2"><button class="btn pri" id="e-ok">확인</button><button class="btn" id="e-no">취소</button></div></div>`;
      const look = async () => {
        const r = await call("살펴보기", q("#e-path").value, q("#e-args").value, K.on(q("#e-con")));
        K.msg(q("#e-msg"), r.ok, r.full ? `→ ${r.full}\n   ${r.text}` : r.text);
      };
      ["#e-path", "#e-args"].forEach(s => q(s).addEventListener("input", look));
      q("#e-con").addEventListener("change", look);
      q("#e-file").onclick = async () => { const f = await API.pick_file("", ["프로그램 (*.py;*.pyw;*.bat;*.cmd;*.exe)", "모든 파일 (*.*)"]); if (f) { q("#e-path").value = await call("상대로", f); look(); } };
      q("#e-dir").onclick = async () => { const f = await API.pick_folder(""); if (f) { q("#e-path").value = await call("상대로", f); look(); } };
      q("#e-no").onclick = () => { q("#p-edit").innerHTML = ""; S.edit = null; };
      q("#e-ok").onclick = async () => {
        const name = q("#e-name").value.trim(), path = q("#e-path").value.trim();
        if (!name || !path) { K.msg(q("#e-msg"), false, "이름과 경로를 적어 주세요"); return; }
        const n = { ...it, name, path, emoji: q("#e-emoji").value.trim() || "🧩", args: q("#e-args").value.trim(), console: K.on(q("#e-con")) };
        n.look = await call("살펴보기", n.path, n.args, n.console);
        if (i == null) S.custom.push(n); else S.custom[i] = n;
        q("#p-edit").innerHTML = ""; S.edit = null; drawCus();
      };
      look();
      q("#e-name").focus();
    };

    el.addEventListener("click", async e => {
      const t = e.target;
      const mv = t.closest("[data-mv]");
      if (mv) { S.order = await call("옮기기", S.order, mv.dataset.mv, Number(mv.dataset.d)); drawRows(); return; }
      const pt = t.closest("[data-part]");
      if (pt) {
        const on = !pt.classList.contains("on"), n = pt.dataset.part.indexOf(".");
        const part = S.rows[pt.dataset.part.slice(0, n)].parts.find(x => x.key === pt.dataset.part.slice(n + 1));
        part.on = on; pt.classList.toggle("on", on); pt.setAttribute("aria-checked", on); return;
      }
      const df = t.closest("[data-delf]"); if (df) { S.files.splice(Number(df.dataset.delf), 1); drawFiles(); return; }
      const ec = t.closest("[data-edc]"); if (ec) { edit(Number(ec.dataset.edc)); return; }
      const uc = t.closest("[data-upc]");
      if (uc) { const i = Number(uc.dataset.upc); if (i > 0) { [S.custom[i - 1], S.custom[i]] = [S.custom[i], S.custom[i - 1]]; drawCus(); } return; }
      const dc = t.closest("[data-delc]");
      if (dc) { const i = Number(dc.dataset.delc); if (K.ask(`'${S.custom[i].name}' 을(를) 런처에서 뺄까요?\n(프로그램 파일은 그대로 둡니다)`)) { S.custom.splice(i, 1); drawCus(); } return; }
    });
    el.addEventListener("keydown", e => { if ((e.key === "Enter" || e.key === " ") && e.target.matches("[data-part]")) { e.preventDefault(); e.target.click(); } });
    el.addEventListener("change", e => {
      const s = e.target;
      if (s.dataset.on) S.rows[s.dataset.on].on = K.on(s);
      if (s.dataset.con != null) S.custom[Number(s.dataset.con)].on = K.on(s);
    });
    const addFile = async 폴더 => {
      const f = 폴더 ? await API.pick_folder("") : await API.pick_file("", ["파이썬 (*.py)", "모든 파일 (*.*)"]);
      if (!f) return;
      const rel = await call("상대로", f);
      if (S.files.every(x => x.path !== rel)) S.files.push({ path: rel, state: await call("파일상태", rel) });
      drawFiles();
    };
    q("#p-addf").onclick = () => addFile(false);
    q("#p-addd").onclick = () => addFile(true);
    q("#p-addc").onclick = () => edit(null);
    q("#p-save").onclick = () => K.busy(q("#p-save"), async () => {
      const rows = Object.values(S.rows);
      const parts = rows.flatMap(r => r.parts.map(p => `${r.key}.${p.key}`));
      const onParts = new Set(rows.flatMap(r => r.parts.filter(p => p.on).map(p => `${r.key}.${p.key}`)));
      try {
        await call("저장", {
          order: S.order, shown: rows.map(r => r.key), off: rows.filter(r => !r.on).map(r => r.key),
          shown_parts: parts, parts_off: parts.filter(p => !onParts.has(p)),
          files: S.files.map(({ state, ...f }) => f), custom: S.custom.map(({ look, ...c }) => c),
        });
        const d2 = await call("읽기");                         // 파일 기능을 다시 읽었으면 그 결과(✓ · ✗)로
        S.files = d2.files; drawFiles();
        K.msg(q("#p-msg"), true, "저장했습니다 — 보고서 카드 목록은 새 런처를 다시 켜면 반영됩니다");
      } catch (err) { K.msg(q("#p-msg"), false, err.message); }
    });
  },
};
