// No browser, network, external programs or real clipboard. Run with node --test.
const {test} = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');
const streamCurtain = require('./stream-curtain.cjs');
const read = file => fs.readFileSync(path.join(__dirname, '../crates/omnidesk-daemon/src', file), 'utf8');
// Mirror the viewer's concat! so the parser sees the complete capture and Studio script.
const html = Array.from(read('web_ui.rs').matchAll(/r###"(.*?)"###|include_str!\("([^"]+)"\)/gs),
  ([, literal, file]) => file ? read(file) : literal).join('');
const script = html.split('<script>')[1].split('</script>')[0];
const controller = script.slice(script.indexOf('  const clipSync ='), script.indexOf('  // Top Bar & Side Panel Controls'));
const keys = script.slice(script.indexOf("  canvas.addEventListener('keydown'"), script.indexOf('  // Mobile Soft Keyboard Bridge'));
const tracking = script.slice(script.indexOf('  let heldButtonsMask ='), script.indexOf("  window.addEventListener('blur', releaseAllInputs)"));
const sendText = script.slice(script.indexOf('  function sendImeText('), script.indexOf('  function syncKeyStripPosition('));
const stream = script.slice(script.indexOf('  function endStreamInputs()'), script.indexOf('  function cancelScheduledMove()'));
const captureStart = script.indexOf('  const region = createRegionCapture(');
const captureHooks = script.slice(captureStart, script.indexOf("  window.addEventListener('keydown'", captureStart));
const AUTO = 'clipboard.auto_sync', BRIDGE = 'input.clipboard_bridge';
const sample = '测试🧑‍💻 e\u0301\t\r\nآخر\n';
const turn = () => new Promise(resolve => setImmediate(resolve));
function deferred() {
  let resolve;
  const promise = new Promise(done => { resolve = done; });
  return {promise, resolve};
}

function setup(opts = {}) {
  const s = {local: 'initial', host: 'initial', seq: 1, epoch: 'mock-1', auto: true,
    bridge: true, focused: true, events: [], notes: [], keys: [], ...opts};
  function element() {
    const set = new Set();
    return {style:{}, value:'', setAttribute(){}, select(){this.selected=true;},
      focus(){document.activeElement=this;}, addEventListener(k, cb){this[k]=cb;},
      classList:{contains:k=>set.has(k),add:k=>set.add(k),remove:k=>set.delete(k),
        toggle:(k,on)=>on ? set.add(k) : set.delete(k)}};
  }
  const canvas = element(), window = element(), nodes = {};
  const el = id => nodes[id] ??= element();
  const document = {...element(), hidden:false, activeElement:canvas, hasFocus:()=>s.focused, getElementById:el};
  const clipboard = {
    async readText() {
      s.events.push('read');
      if (s.denyRead) throw Object.assign(Error(), {name:'NotAllowedError'});
      if (s.delayRead) await s.delayRead;
      return s.local;
    },
    async writeText(text) {
      s.events.push('write');
      if (s.denyWrite) throw Object.assign(Error(), {name:'NotAllowedError'});
      if (s.writeError) throw Object.assign(Error(), {name:s.writeError});
      s.local = text;
    }
  };
  const response = (body, status = 200) => ({status, ok:status < 400, json:async()=>body});
  const hostCopy = text => { s.seq++; s.host = text; };
  const fetch = async (url, options) => {
    const body = options.body && JSON.parse(options.body);
    if (url.startsWith('/api/plugins/')) {
      s.events.push('toggle');
      if (s.toggleError) return response({ok:false}, 500);
      if (url.includes(AUTO)) s.auto = body.enabled; else s.bridge = body.enabled;
      return response({ok:true, enabled:body.enabled});
    }
    assert.match(url, /^\/api\/clipboard(\?|$)/);
    const q = new URLSearchParams(url.split('?')[1]);
    const auto = body ? body.automatic : q.has('since');
    s.events.push(body ? 'post' : 'get');
    if (s.unauthorized) return response({ok:false}, 401);
    if (!s.bridge || (auto && !s.auto)) return response({ok:false,bridge:s.bridge,auto_sync:s.auto},403);
    if (!body) {
      const changed = q.get('epoch') !== s.epoch || Number(q.get('since')) !== s.seq;
      const answer = {ok:true, seq:s.seq, epoch:s.epoch, auto_sync:!s.lateOff && s.auto, changed,
        ...(changed ? {text:s.host} : {})};
      if (s.delayGet) await s.delayGet; // Deliberately ignore abort, simulating an already dispatched reply.
      if (s.getError) return response({ok:false}, 502);
      return response(answer);
    }
    if (s.delayPost) await s.delayPost;
    if (s.postError === 'offline') throw Error('offline');
    if (s.postError === 'os') return response({ok:true,synced_os:false,epoch:s.epoch,seq:s.seq+1,auto_sync:true});
    if (s.postError === 'http') return response({ok:false}, 502);
    if (auto && (body.type_into_focus || body.base?.epoch !== s.epoch || body.base?.seq !== s.seq)) {
      return response({ok:false,auto_sync:true},409);
    }
    hostCopy(body.text);
    s.events.push('verified');
    if (s.postError === 'lost-ack') throw Error('lost response');
    return response({ok:true,synced_os:true,seq:s.seq,epoch:s.epoch,auto_sync:s.auto});
  };
  const recordKey = data => { s.keys.push(data); if (data.pressed) s.events.push('key:'+data.key); };
  let tick;
  const ctx = {canvas, window, document, navigator:{clipboard}, fetch, setTimeout, clearTimeout, AbortController, fastMove:false,
    curtain:streamCurtain(script),
    createRegionCapture({releaseInput}) {
      return {blocked:()=>!!s.captureModal, invalidate:reason=>s.invalidations.push(reason),
        open(){ releaseInput(); s.captureModal=true; }, close(){ s.captureModal=false; }};
    },
    triggerSnapshotDownload(){}, cancelScheduledMove(){}, resetStick(){}, longPressTimer:null, vmDragLockBtn:element(),
    isAuthenticated:true, ws:{readyState:1,send:msg=>recordKey(JSON.parse(msg))},
    pluginEnabledMap:{[AUTO]:s.auto, [BRIDGE]:s.bridge}, renderQuickDock(){},
    showToast:m=>s.notes.push(m), setInterval:f=>{tick=f;},
    sendKeyTap:(key, code)=>{for(const pressed of [true,false]) recordKey({key,code,pressed});}};
  vm.runInNewContext(`${tracking}\n${sendText}\n${captureHooks}\n${controller}\n${keys}\n${stream}\nObject.assign(globalThis, {sync:clipSync, region, heldKeys, physicalKeys});`, ctx, {timeout:1000});
  const key = (type, key, code, mods={}) => canvas[type]({key,code,preventDefault(){},stopPropagation(){},...mods});
  const paste = () => {
    key('keydown','Control','ControlLeft',{ctrlKey:true});
    key('keydown','v','KeyV',{ctrlKey:true});
    key('keyup','v','KeyV',{ctrlKey:true});
    key('keyup','Control','ControlLeft');
  };
  return {s, ctx, canvas, window, document, el, hostCopy, sync:ctx.sync, tick, paste, key};
}

test('Studio embeds the controller and the complete script parses', () => {
  assert.ok(controller.includes('const clipSync ='));
  new vm.Script(script);
});

test('both directions preserve Unicode and empty text without feedback loops', async () => {
  const {s,tick,hostCopy} = setup();
  await tick();
  for (const text of [sample, '', ' \n\t']) {
    s.local = text;
    await tick();
    assert.equal(s.host, text);
  }
  for (const text of [sample, '', ' \n\t']) {
    hostCopy(text);
    await tick();
    assert.equal(s.local,text);
  }
  await tick();
  assert.equal(s.events.filter(x=>x==='post').length,3);
  assert.equal(s.events.filter(x=>x==='write').length,3);
  assert.ok(!s.notes.join('').includes(sample));
});

test('startup mismatch is non-destructive until the next copy on either side', async () => {
  for (const side of ['local','host']) {
    const {s,tick,hostCopy} = setup({host:'different'});
    await tick(); await tick();
    assert.equal(s.local,'initial'); assert.equal(s.host,'different');
    if (side==='local') s.local=sample; else hostCopy(sample);
    await tick();
    assert.equal(s.host,sample); assert.equal(s.local,sample);
  }
});

for (const error of ['offline','os','http','lost-ack']) {
  test(`failed ${error} POST retries or reconciles without a false acknowledgement`, async () => {
    const {s,tick} = setup();
    await tick();
    s.local=sample; s.postError=error;
    await tick();
    assert.ok(s.notes.length);
    s.postError=null;
    await tick();
    assert.equal(s.host,sample);
    assert.equal(s.events.filter(x=>x==='post').length,error==='lost-ack'?1:2);
  });
}

test('permission denial cannot echo stale local data; focus retries the remote write', async () => {
  const {s,tick,window,hostCopy} = setup();
  await tick(); hostCopy(sample); s.denyWrite=true;
  await tick(); await window.focus();
  assert.equal(s.local,'initial'); assert.equal(s.host,sample);
  s.denyWrite=false; await window.focus();
  assert.equal(s.local,sample); assert.ok(!s.events.includes('post'));
});

test('denied browser read pauses polling without overwriting either side, then recovers on focus', async () => {
  const {s,tick,window,hostCopy}=setup();
  await tick(); s.denyRead=true; hostCopy(sample);
  await tick(); const calls=s.events.length; await tick();
  assert.equal(s.events.length,calls); assert.equal(s.local,'initial'); assert.equal(s.host,sample);
  s.denyRead=false; await window.focus(); assert.equal(s.local,sample);
});

test('a disconnected permission prompt cannot stall the new socket or post late data', async () => {
  const {s,tick,sync,hostCopy,ctx}=setup(); await tick();
  const gate=deferred(); s.delayRead=gate.promise;
  const pending=tick(); await turn(); sync.pause();
  await turn(); s.delayRead=null; ctx.ws={readyState:1}; hostCopy(sample); await sync.resume();
  assert.equal(s.local,sample); gate.resolve(); await pending;
  assert.equal(s.events.filter(x=>x==='post').length,0);
});

test('host read failure never supplies a cached value or authorizes an upload', async () => {
  const {s,tick}=setup(); await tick(); s.local=sample; s.getError=true;
  await tick(); assert.equal(s.host,'initial'); assert.ok(!s.events.includes('post'));
  s.getError=false; await tick(); assert.equal(s.host,sample);
});

for (const name of ['Error','TimeoutError','AbortError','NotReadableError']) {
  test(`transient browser writes retry without requiring a click: ${name}`, async () => {
    const {s,tick,hostCopy} = setup();
    await tick(); hostCopy(sample); s.writeError=name;
    await tick();
    assert.equal(s.local,'initial');
    s.writeError=null; await tick();
    assert.equal(s.local,sample);
    await tick();
    assert.equal(s.events.filter(x=>x==='write').length,2);
    assert.ok(!s.events.includes('post'));
  });
}

for (const name of ['NotAllowedError','SecurityError']) {
  test(`permission failure pauses writes between polls: ${name}`, async () => {
    const {s,tick,hostCopy,window} = setup();
    await tick(); hostCopy(sample); s.writeError=name;
    await tick(); s.writeError=null; await tick();
    assert.equal(s.local,'initial');
    assert.equal(s.events.filter(x=>x==='write').length,1);
    await window.focus();
    assert.equal(s.local,sample);
    assert.ok(!s.events.includes('post'));
  });
}

test('retry reconciles the newest remote text rather than replaying a failed write', async () => {
  const {s,tick,hostCopy}=setup();
  await tick(); hostCopy('outdated'); s.writeError='TimeoutError';
  await tick(); hostCopy(''); s.writeError=null; await tick();
  assert.equal(s.local,'');
  assert.equal(s.host,'');
  assert.ok(!s.events.includes('post'));
});

test('a delayed poll cannot race a local upload or write after blur', async () => {
  const {s,tick,window,hostCopy} = setup();
  await tick();
  const gate=deferred(); s.delayGet=gate.promise;
  const before=tick(); await turn(); s.local=sample;
  tick(); window.focus();
  assert.equal(s.events.filter(x=>x==='get').length,2);
  gate.resolve(); await before;
  assert.equal(s.host,sample);
  const late=deferred(); s.delayGet=late.promise; hostCopy('next');
  const pending=tick(); await turn(); s.focused=false; window.blur(); late.resolve(); await pending;
  assert.equal(s.local,sample);
  s.focused=true; await window.focus(); assert.equal(s.local,'next');
});

test('off, unauthenticated, unknown, hidden, unfocused and disconnected clients do no automatic I/O', async () => {
  for (const change of [h=>h.ctx.pluginEnabledMap[AUTO]=false,h=>h.ctx.pluginEnabledMap[BRIDGE]=false,
    h=>delete h.ctx.pluginEnabledMap[AUTO],h=>h.ctx.isAuthenticated=false,h=>h.document.hidden=true,
    h=>h.s.focused=false,h=>h.ctx.ws.readyState=3]) {
    const h=setup(); change(h); await h.tick(); await h.window.focus();
    assert.deepEqual(h.s.events,[]);
  }
});

test('server disable, expired session and failed settings update fail closed', async () => {
  for (const opts of [{lateOff:true},{unauthorized:true}]) {
    const {s,tick,sync}=setup(opts); await tick(); await tick();
    assert.deepEqual(s.events,['get']); assert.equal(sync.enabled(),false);
  }
  const {s,sync,tick}=setup({toggleError:true});
  const version=sync.version(); await sync.toggle();
  sync.applyPlugin({id:AUTO,enabled:true},version); await tick();
  assert.deepEqual(s.events,['toggle']); assert.equal(sync.enabled(),false);
});

test('disabling during a read cancels upload, and clicks do not flush stale data', async () => {
  const {s,tick,sync,canvas}=setup(); await tick();
  const delay=deferred(); s.delayRead=delay.promise; s.local=sample;
  const work=tick(); await turn(); await sync.toggle(); delay.resolve(); await work;
  canvas.pointerdown(); await tick();
  assert.equal(s.host,'initial'); assert.equal(s.local,sample); assert.equal(sync.enabled(),false);
});

test('reconnect after daemon restart still observes same-numbered revisions and protects conflicts', async () => {
  const {s,tick,sync,ctx}=setup(); await tick(); sync.pause(); ctx.ws.readyState=3;
  s.host=sample; s.epoch='mock-2'; await tick(); assert.equal(s.local,'initial');
  ctx.ws.readyState=1; await sync.resume(); assert.equal(s.local,sample);
  sync.pause(); s.local='local change'; s.host='remote change'; s.seq++; await sync.resume();
  assert.equal(s.local,'local change'); assert.equal(s.host,'remote change');
  assert.match(s.notes.at(-1),/两端/);
});

test('real stream lifecycle hooks retire the old transaction and reconcile on open', async () => {
  const {s,tick,ctx,hostCopy}=setup(); await tick();
  Object.assign(ctx, {
    WebSocket: class { readyState=0; close(){this.readyState=3; this.onclose?.();} },
    location:{protocol:'https:',host:'synthetic.invalid'}, qualityTier:1, traceMoves:false, mic:{stop(){}},
    reconnectTimer:null, monitors:[], renderHudMonitors(){}, renderDisplayPane(){},
    rafPresentId:17, cancelAnimationFrame(id){s.retiredFrame=id;}
  });
  s.invalidations=[];
  const gate=deferred(); s.delayGet=gate.promise; hostCopy('first');
  const old=tick(); await turn(); ctx.connectStream(2); gate.resolve(); await old;
  assert.equal(s.local,'initial'); assert.equal(s.retiredFrame,17); hostCopy('second');
  ctx.ws.readyState=1; ctx.ws.onopen(); await turn(); assert.equal(s.local,'second');
  if (ctx.curtain) assert.equal(ctx.curtain.label(),'暗屏');
  ctx.ws.close(); clearTimeout(ctx.reconnectTimer);
  assert.equal(s.invalidations.length,2);
  if (ctx.curtain) {
    assert.deepEqual(ctx.curtain.calls, ['disconnect','refresh','GET /api/plugins/curtain/status','disconnect']);
    assert.equal(ctx.curtain.label(),'待核');
  }
  const before=s.events.length; await tick(); assert.equal(s.events.length,before);
});

test('capture selection or review blocks clipboard I/O and retires delayed replies even after close', async () => {
  const {s,tick,ctx,hostCopy,canvas,window}=setup(); await tick();
  const gate=deferred(); s.delayGet=gate.promise; hostCopy('obsolete');
  const old=tick(); await turn(); ctx.region.open();
  const before=s.events.length;
  await tick(); await window.focus();
  canvas.paste({clipboardData:{types:['text/plain'],getData(){assert.fail('read during capture');}}});
  assert.equal(s.events.length,before);
  ctx.region.close(); hostCopy(sample); gate.resolve(); await old;
  assert.equal(s.local,'initial');
  await tick(); assert.equal(s.local,sample);
  assert.equal(s.events.filter(x=>x==='write').length,1);
  assert.ok(!s.events.includes('post'));
});

test('opening capture cancels delayed paste and Enter; a swallowed keyup cannot stick the next V', async () => {
  const {s,tick,ctx,key}=setup(); await tick(); s.local=sample;
  const gate=deferred(); s.delayPost=gate.promise;
  key('keydown','v','KeyV',{ctrlKey:true}); key('keydown','Enter','Enter'); await turn();
  assert.ok(s.events.includes('post'));
  ctx.region.open(); ctx.region.close(); gate.resolve(); await turn();
  assert.deepEqual(s.keys,[]);
  key('keydown','v','KeyV'); key('keyup','v','KeyV');
  assert.deepEqual(s.keys.map(k=>[k.key,k.pressed]),[['v',true],['v',false]]);
  assert.equal(ctx.heldKeys.size,0);
});

test('host copy during POST yields conflict without blind overwrite', async () => {
  const {s,tick,hostCopy}=setup(); await tick();
  const delay=deferred(); s.delayPost=delay.promise; s.local='new local';
  const work=tick(); await turn(); hostCopy('new host'); delay.resolve(); await work; await tick();
  assert.equal(s.host,'new host'); assert.equal(s.local,'new local');
  assert.equal(s.events.filter(x=>x==='post').length,1);
});

test('paste waits for verified write and replays released modifiers exactly once', async () => {
  const {s,tick,paste}=setup(); await tick(); s.local=sample;
  const delay=deferred(); s.delayPost=delay.promise; paste(); await turn();
  assert.equal(s.keys.filter(k=>k.key==='v').length,0);
  delay.resolve(); await turn();
  assert.equal(s.host,sample);
  assert.ok(s.events.indexOf('key:v')>s.events.indexOf('verified'));
  assert.deepEqual(s.keys.slice(-4).map(k=>[k.key,k.pressed]),[['Control',true],['v',true],['v',false],['Control',false]]);
});

test('paste is not sent on failure, a changed destination, disconnect, or disable', async () => {
  for(const cancel of [h=>h.s.postError='os',h=>h.canvas.pointerdown(),h=>h.sync.pause(),h=>h.sync.toggle()]) {
    const h=setup(); await h.tick(); h.s.local=sample;
    const delay=deferred(); h.s.delayPost=delay.promise; h.paste(); await turn();
    await cancel(h); delay.resolve(); await turn();
    assert.ok(!h.s.keys.some(k=>k.key==='v'));
  }
});

test('immediate Enter never overtakes a paste or runs after failed upload', async () => {
  for(const fail of [true,false]) {
    const {tick,s,paste,key}=setup(); await tick(); s.local=sample;
    const gate=deferred(); s.delayPost=gate.promise; if(fail) s.postError='http';
    paste(); key('keydown','Enter','Enter'); key('keyup','Enter','Enter'); await turn();
    assert.ok(!s.events.includes('key:Enter'));
    gate.resolve(); await turn();
    assert.deepEqual(s.events.filter(x=>['key:v','key:Enter'].includes(x)),fail?[]:['key:v','key:Enter']);
  }
});

test('queued strokes keep physical identity and send Unicode as text after verified paste', async () => {
  const {tick,s,paste,key,ctx}=setup(); await tick(); s.local=sample;
  const gate=deferred(); s.delayPost=gate.promise; paste();
  key('keydown','A','KeyA',{keyCode:65}); key('keyup','a','KeyA',{keyCode:65});
  key('keydown','中','KeyZ'); key('keyup','中','KeyZ');
  key('keydown','Shift','ShiftLeft',{keyCode:16}); await turn();
  assert.deepEqual(s.keys.map(k=>k.key),['Control','Control']);
  gate.resolve(); await turn();
  assert.deepEqual(s.keys.slice(-5),[
    {type:'key',key:'Control',code:17,pressed:false},
    {type:'key',key:'A',code:65,pressed:true},
    {type:'key',key:'A',code:65,pressed:false},
    {type:'text',text:'中'},
    {type:'key',key:'Shift',code:16,pressed:true},
  ]);
  key('keyup','Shift','ShiftLeft');
  assert.deepEqual(s.keys.at(-1),{type:'key',key:'Shift',code:16,pressed:false});
  assert.equal(ctx.heldKeys.size,0); assert.equal(ctx.physicalKeys.size,0);
});

test('canvas focus change cancels queued modifiers and text even if focus returns', async () => {
  const {tick,s,paste,key,ctx,canvas}=setup(); await tick(); s.local=sample;
  const gate=deferred(); s.delayPost=gate.promise; paste();
  key('keydown','Alt','AltLeft'); key('keydown','文','KeyW'); await turn();
  canvas.blur(); canvas.focus(); gate.resolve(); await turn();
  assert.deepEqual(s.keys.map(k=>[k.key,k.pressed]),[['Control',true],['Control',false]]);
  assert.equal(ctx.heldKeys.size,0); assert.equal(ctx.physicalKeys.size,0);
});

test('native text paste still works with no asynchronous browser clipboard API', async () => {
  const {ctx,canvas,s,tick}=setup(); delete ctx.navigator.clipboard;
  await tick(); assert.deepEqual(s.events,[]);
  canvas.paste({preventDefault(){},clipboardData:{types:['text/plain'],getData:()=>sample}}); await turn();
  assert.equal(s.host,sample); assert.ok(s.events.indexOf('key:v')>s.events.indexOf('verified'));
});

test('sharing off keeps the original remote keyboard path and does not read local text', async () => {
  const {s,paste}=setup({auto:false}); paste(); await turn();
  assert.deepEqual(s.events,['key:Control','key:v']);
});

test('shift-insert and command-paste retain their original modifier rather than forcing Ctrl', async () => {
  for (const [name,code,mod,flag] of [['Insert','Insert','Shift','shiftKey'],['v','KeyV','Meta','metaKey']]) {
    const {s,tick,key}=setup(); await tick(); s.local=sample;
    key('keydown',name,code,{[flag]:true}); key('keyup',name,code); await turn();
    assert.equal(s.host,sample);
    assert.deepEqual(s.keys.map(k=>k.key),[mod,name,name,mod]);
  }
});

test('manual read does not acknowledge a revision; failed manual copy is not success', async () => {
  const {s,sync,tick,el,hostCopy}=setup(); await tick(); hostCopy(sample); sync.open();
  await el('btn-clip-pull').onclick(); assert.equal(el('clip-textarea').value,sample);
  s.denyWrite=true; await el('btn-clip-copy').onclick();
  assert.equal(el('clip-textarea').selected,true); assert.match(el('clip-status').textContent,/未确认/);
  s.denyWrite=false; sync.close(); await turn(); assert.equal(s.local,sample);
});

test('manual controls remain usable with auto off, but still require the bridge and honest OS acknowledgement', async () => {
  const {s,sync,el}=setup({auto:false}); sync.open(); el('clip-textarea').value=sample;
  s.postError='os'; await el('btn-clip-push').onclick(); assert.match(el('clip-status').textContent,/未确认/);
  s.postError=null; await el('btn-clip-push').onclick(); assert.equal(s.host,sample);
  await sync.setPlugin(BRIDGE,false); const before=s.events.length;
  await el('btn-clip-pull').onclick(); await el('btn-clip-copy').onclick();
  assert.equal(s.events.length,before);
});
