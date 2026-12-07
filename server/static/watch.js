'use strict';
// Token exists only in this closure: never URL, disk, cookie or console.
(() => {
  const $ = id => document.getElementById(id);
  let token = '', config = null, timer = null, dirty = false;
  const bools = ['rain_on','warnings_on','telegram_on','image'];
  const selects = ['source_mode'];
  const nums = ['threshold_mm','repeat_step_mm','hours','interval_sec','stale_sec'];
  const message = (text, good=false) => { $('message').textContent=text; $('message').className=good?'good':''; };
  function lock() {
    token=''; config=null; clearTimeout(timer); $('token').value='';
    $('panel').hidden=true; $('login').hidden=false; $('logout').hidden=true;
  }
  async function api(path, method='GET', data) {
    const options={method, headers:{'Authorization':'Bearer '+token}, cache:'no-store', credentials:'omit'};
    if (data !== undefined) { options.headers['Content-Type']='application/json'; options.body=JSON.stringify(data); }
    const r=await fetch('/api/watch/'+path,options);
    const result=await r.json();
    if (r.status===401) lock();
    if (!r.ok || result.ok===false) throw new Error(result.error || '전송 실패. 선택한 대화방과 서버 상태를 확인하세요.');
    return result;
  }
  function fill(cfg, allowed) {
    config=cfg;
    bools.forEach(k=>$(k).checked=cfg[k]); nums.forEach(k=>$(k).value=cfg[k]);
    selects.forEach(k=>$(k).value=cfg[k] || 'auto');
    $('recipients').replaceChildren();
    if (!allowed.length) $('recipients').textContent='허용한 대화방이 없습니다. PC 봇 설정에서 먼저 허용하세요.';
    allowed.forEach(cid=>{
      const label=document.createElement('label'), input=document.createElement('input');
      input.type='checkbox'; input.value=String(cid); input.checked=cfg.recipients.includes(cid);
      label.append(input,document.createTextNode('허용 대화방 '+cid)); $('recipients').append(label);
    });
    dirty=false; $('dirty').textContent='저장된 설정';
  }
  function time(value) {
    return value ? new Date(value*1000).toLocaleString('ko-KR',{timeZone:'Asia/Seoul',hour12:false})+' KST':'아직 없음';
  }
  function render(s) {
    config=s.config;
    $('master').textContent=config.enabled?'감시모드 끄기':'감시모드 켜기';
    $('master').setAttribute('aria-pressed',String(config.enabled));
    $('masterStatus').textContent=config.enabled?'켜짐 · NAS에서 계속 확인합니다':'꺼짐 · 자동 조회와 자동 전송이 멈췄습니다';
    $('summary').textContent=s.error || ('마지막 조회 '+time(s.last_check)+' · '+(s.busy?'처리 중':s.running?'서비스 실행 중':'서비스 중지'));
    const rain=s.channels.rain, wrn=s.channels.warnings;
    const sources=[rain?.data?.source,wrn?.data?.source].filter(Boolean);
    $('sourceStatus').textContent='자료 출처 · '+(sources.length ? [...new Set(sources)].join(' / ') : s.source || '아직 확인 전');
    $('rainStatus').textContent=!rain?'아직 조회하지 않았습니다':!rain.enabled?'감시 꺼짐':rain.error ||
      (rain.data.peak+'mm · '+rain.data.sigun+' '+rain.data.emd+' · '+rain.data.at+'\n발표 '+rain.data.tmfc+' KST');
    $('warningsStatus').textContent=!wrn?'아직 조회하지 않았습니다':!wrn.enabled?'감시 꺼짐':wrn.error ||
      (Object.keys(wrn.data.items).length+'건 · 수집 '+time(wrn.data.stamp)+'\n'+Object.keys(wrn.data.items).slice(0,6).join('\n'));
    if (wrn?.map_error) $('warningsStatus').textContent += '\n' + wrn.map_error;
    $('delivery').textContent='전송 대기 '+s.pending+'건 · 마지막 전송 '+time(s.last_sent)+(s.delivery_error?' · '+s.delivery_error:'');
  }
  async function refresh(initial=false) {
    const s=await api('status');
    if(initial) fill(s.config,s.allowed_chats);
    render(s);
  }
  async function poll() {
    if (!token) return;
    try { await refresh(); } catch(e) { message(e.message); }
    if(token) timer=setTimeout(poll,5000);
  }
  $('loginForm').addEventListener('submit',async e=>{
    e.preventDefault(); token=$('token').value.trim(); $('token').value='';
    try { await refresh(true); $('panel').hidden=false; $('login').hidden=true; $('logout').hidden=false; message('연결되었습니다.',true); clearTimeout(timer); timer=setTimeout(poll,5000); }
    catch(e) { lock(); message(e.message); }
  });
  $('logout').addEventListener('click',()=>{lock();message('잠겼습니다.');});
  $('settings').addEventListener('input',()=>{dirty=true;$('dirty').textContent='저장하지 않은 변경사항';});
  $('settings').addEventListener('submit',async e=>{
    e.preventDefault(); const value={}; bools.forEach(k=>value[k]=$(k).checked); nums.forEach(k=>value[k]=Number($(k).value));
    selects.forEach(k=>value[k]=$(k).value);
    value.recipients=[...$('recipients').querySelectorAll('input:checked')].map(el=>Number(el.value));
    try { await api('config','PUT',value); await refresh(true); message('설정이 저장되어 바로 적용되었습니다.',true); }
    catch(e) { message(e.message); }
  });
  $('master').addEventListener('click',async()=>{
    const button=$('master');button.disabled=true;
    try { await api('config','PUT',{enabled:!config.enabled}); await refresh(); message('감시 스위치를 변경했습니다.',true); }
    catch(e) { message(e.message); } finally { button.disabled=false; }
  });
  $('check').addEventListener('click',async()=>{
    try { await api('check','POST',{}); message('조회 요청을 접수했습니다. 꺼진 상태에서는 자료 확인만 하며 알림은 보내지 않습니다.',true); }
    catch(e) {message(e.message);}
  });
  $('test').addEventListener('click',async()=>{
    if(dirty) {message('설정을 먼저 저장한 뒤 테스트하세요.');return;}
    if(!confirm('저장된 수신 대화방에 테스트 알림을 실제로 보낼까요?'))return;
    const button=$('test');button.disabled=true;
    try {const r=await api('test','POST',{});message('테스트 전송 완료 · '+r.sent+'곳',true);}
    catch(e){message(e.message);}finally{button.disabled=false;}
  });
  // Strip accidental query/fragment secrets from browser history without using them.
  if(location.search || location.hash) history.replaceState(null,'','/watch');
})();
