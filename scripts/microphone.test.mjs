// Offline only. Node 22 + happy-dom. No browser, network, permissions, daemons or devices.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { Script, runInNewContext } from 'node:vm';
import { readFileSync } from 'node:fs';
const { Window } = await import(process.env.HAPPY_DOM || 'happy-dom');
const read = file => readFileSync(new URL('../crates/omnidesk-daemon/src/' + file, import.meta.url),'utf8');
const ui = Array.from(read('web_ui.rs').matchAll(/r###"(.*?)"###|include_str!\("([^"]+)"\)/gs),
  ([, literal, file]) => file ? read(file) : literal).join('');
new Script(ui.split('<script>')[1].split('</script>')[0]); // Parse the whole embedded script, run only the handlers below.
function section(start,end) {
  const a=ui.indexOf(start), b=ui.indexOf(end,a);
  assert(a>=0 && b>a, `Missing section: ${start}`);
  return ui.slice(a,b);
}
const code = [section('let railLayout =', 'function cancelScheduledMove('),
  section('function syncFullscreenState()',"document.getElementById('btn-zen').onclick"),
  section('const mic = (() =>', 'const PLUGIN_LABELS ='),
  '({mic,connectStream})'].join('\n');

function fixture(t) {
  const window = new Window({settings:{disableJavaScriptEvaluation:true,disableJavaScriptFileLoading:true,
    disableCSSFileLoading:true, disableIframePageLoading:true}});
  t.after(()=>window.happyDOM.close());
  const {document} = window;
  document.body.innerHTML = '<div id="topbar"></div><canvas tabindex="0"></canvas>' +
    section('<div id="mic-banner"','<!-- Unfamiliar IP') + section('<div class="group" id="mic-panel"','<div class="group" id="plugin-list"');
  const get = id => document.getElementById('mic-'+id);
  const start=get('start'), allow=get('allow'), banner=get('banner'), status=get('status');
  const tracks=[], calls=[], sockets=[], contexts=[], nodes=[], timers=new Map(), requests=[];
  const noop=()=>{};
  const options={}, permission={state:'granted',onchange:null};
  const mediaDevices={async getUserMedia(constraints) {
    calls.push(constraints);
    if (options.grant) await options.grant;
    if (options.denial) throw {name:options.denial};
    const track={readyState:'live',stops:0,stop(){this.stops++; this.readyState='ended';}};
    tracks.push(track);
    return {getTracks:()=>[track], getAudioTracks:()=>[track]};
  }};
  class Socket {
    constructor(url) {this.url=url; this.readyState=0; this.sent=[]; this.bufferedAmount=0; sockets.push(this);}
    open(){this.readyState=1; this.onopen?.();}
    send(data){assert.equal(this.readyState,1); this.sent.push(data);}
    message(data){this.onmessage?.({data});}
    close(){this.readyState=3; this.onclose?.();}
  }
  class Context {
    constructor({sampleRate}) { this.sampleRate=sampleRate; contexts.push(this); }
    async resume() {}
    async close(){this.closed=true;}
    audioWorklet={addModule:async blob=>{
      if (options.moduleError) throw {name:'NotAllowedError'};
      const src=await blob.text();
      runInNewContext(src,{AudioWorkletProcessor:class {port={};},
        registerProcessor:(name,cls)=>{assert.equal(name,'omnidesk-mic');this.worklet=new cls();}},{timeout:200});
    }};
    createMediaStreamSource(){
      return {connect:node=>{this.connected=node;},disconnect:()=>{this.connected=null;}};
    }
  }
  class Node {
    constructor(ctx,name,opts) {
      assert.equal(opts.numberOfOutputs,0); assert.equal(name,'omnidesk-mic');
      this.worklet=ctx.worklet;
      this.port={postMessage:()=>ctx.worklet.port.onmessage(), close:()=>{this.closed=true;}};
      ctx.worklet.port.postMessage=(data,transfer)=>{
        const copy=structuredClone(data,{transfer});
        // Real ports deliver asynchronously, after incrementing the worklet credit counter.
        queueMicrotask(()=>this.port.onmessage?.({data:copy}));
      };
      nodes.push(this);
    }
    disconnect(){this.disconnected=true;}
  }
  window.AudioWorkletNode=Node; window.isSecureContext=true;
  const env={window,document,location:{protocol:'https:',host:'desktop.example:8443'},
    navigator:{mediaDevices,userActivation:{isActive:true},permissions:{query:async()=>permission}},AudioContext:Context,AudioWorkletNode:Node,
    Blob,URL:{createObjectURL:blob=>blob,revokeObjectURL:noop},WebSocket:Socket,
    ws:null,isAuthenticated:true,currentMon:0,monitors:[],qualityTier:0,reconnectTimer:null,reconnectDelay:700,
    traceMoves:false,rafPresentId:0,endStreamInputs:noop,region:{invalidate:noop},curtain:{refresh:noop},clipSync:{resume:noop},
    setTimeout:(fn,ms)=>{timers.set(fn,ms);return fn;},clearTimeout:fn=>timers.delete(fn),
    fetch:async(url,init)=>{
      assert.equal(url,'/api/plugins/audio.remote_microphone/toggle');
      const {enabled}=JSON.parse(init.body);requests.push(enabled);
      return {ok:true,json:async()=>({ok:true,enabled})};
    },releaseAllInputs:noop,renderHudMonitors:noop,renderDisplayPane:noop,showToast:noop,syncViewport:noop};
  const {mic,connectStream}=runInNewContext(code,env,{timeout:500});
  connectStream(0); const desktop=sockets[0]; desktop.open();
  const policy=enabled=>mic.policy([{id:mic.id,enabled}]);
  const click=()=>start.onclick({isTrusted:true}); // Synthetic trusted-click boundary, never a real gesture.
  const stop=()=>get('stop').click();
  const ticket=(ticket='mock-once')=>desktop.message(JSON.stringify({event:'mic_ticket',ticket}));
  const runTimer=ms=>{
    const entry=[...timers].find(([,delay])=>delay===ms); assert(entry,`no ${ms} ms timer`);
    timers.delete(entry[0]); entry[0]();
  };
  async function ready(){
    policy(true); await click(); assert.deepEqual(desktop.sent,['mic:request']);
    assert(!banner.hidden); assert.equal(banner.dataset.capturing,'true');
    ticket(); const audio=sockets[1]; assert.equal(audio.url,'wss://desktop.example:8443/ws/microphone');
    audio.open(); assert.deepEqual(audio.sent,['mock-once']); assert.equal(nodes.length,0);
    audio.message('ready'); assert.equal(nodes.length,1); assert.equal(contexts[0].connected,nodes[0]);
    return audio;
  }
  async function frame(samples=new Float32Array(480)) {
    nodes[0].worklet.process([[samples]]); await Promise.resolve();
  }
  function stopped() {
    assert(banner.hidden); assert.equal(get('indicator').textContent,'');
    assert.equal(permission.onchange,null);
    for (const c of contexts) {assert(c.closed); assert(!c.connected);}
    for (const tr of tracks) assert.equal(tr.stops,1);
    for (const n of nodes) assert(n.closed && n.disconnected);
    for (const s of sockets.filter(s=>s.url.endsWith('/ws/microphone'))) assert.equal(s.readyState,3);
  }
  return {window,document,get,start,allow,banner,status,options,env,contexts,tracks,sockets,nodes,permission,
    desktop,requests,calls,connectStream,policy,click,stop,ticket,ready,frame,runTimer,stopped};
}

const check=(name,fn)=>test(name,t=>fn(fixture(t)));
check('disabled, host toggle, untrusted click, English, Escape, blur and fullscreen never capture',async f=>{
  await f.click(); f.policy(false); await f.click(); assert(f.start.disabled);
  f.allow.checked=true; await f.allow.onchange(); assert.deepEqual(f.requests,[true]);
  assert(!f.start.disabled); f.start.click();
  const canvas=f.document.querySelector('canvas'); canvas.focus(); canvas.click();
  for(const key of ['b','a','b','Escape']) canvas.dispatchEvent(new f.window.KeyboardEvent('keydown',{key,bubbles:true}));
  f.window.dispatchEvent(new f.window.Event('blur'));
  f.document.dispatchEvent(new f.window.Event('fullscreenchange')); f.runTimer(60);
  f.env.navigator.userActivation.isActive=false; await f.click();
  assert.equal(f.calls.length,0); assert.equal(f.sockets.length,1); f.stopped();
});
check('HTTP, unauthenticated or offline desktop: fail before browser request',async f=>{
  f.policy(true); f.env.location.protocol='http:'; await f.click(); assert.match(f.status.textContent,/HTTPS/);
  f.env.location.protocol='https:'; f.env.isAuthenticated=false; await f.click();
  f.env.isAuthenticated=true; f.desktop.close(); await f.click(); assert.equal(f.calls.length,0); f.stopped();
});
for(const [error,reason] of [['NotAllowedError',/未允许/],['NotReadableError',/忙/],['NotFoundError',/没有麦克风/]]) {
  check(`browser ${error}: specific failure, no audio socket or auto-retry`,async f=>{
    f.options.denial=error; f.policy(true); await f.click(); assert.match(f.status.textContent,reason);
    assert.equal(f.calls.length,1); assert.equal(f.sockets.length,1); assert.deepEqual(f.desktop.sent,[]); f.stopped();
  });
}
check('worklet initialization failure is not called a permission denial',async f=>{
  f.options.moduleError=true; f.policy(true); await f.click(); assert.match(f.status.textContent,/初始化/);
  assert.deepEqual(f.desktop.sent,[]); f.stopped();
});
for (const reason of ['stop','desktop-loss','timeout']) {
  check(`pending permission: ${reason} fences a late grant`,async f=>{
    let grant; f.options.grant=new Promise(resolve=>{grant=resolve;}); f.policy(true);
    const pending=f.click(); await f.click(); assert.equal(f.calls.length,1); assert(!f.banner.hidden);
    if (reason==='stop') f.stop(); else if(reason==='timeout') f.runTimer(30000); else f.desktop.close();
    grant(); await pending; f.ticket(); assert.equal(f.tracks.length,1); assert.equal(f.sockets.length,1); f.stopped();
  });
}
check('server rejects session: no capture left open',async f=>{
  f.policy(true); await f.click(); f.ticket(null); assert.equal(f.sockets.length,1); f.stopped();
});
check('synthetic PCM: exact 20 ms signed LE frame across worklet blocks, visible live, explicit stop',async f=>{
  const audio=await f.ready(); const samples=new Float32Array(480);
  samples.set([-2,-1,0,1,2]); await f.frame(samples.slice(0,128)); assert.equal(audio.sent.length,1);
  await f.frame(samples.slice(128)); assert.equal(audio.sent[1].byteLength,960);
  assert.deepEqual([...new Uint8Array(audio.sent[1],0,10)],[0,128,0,128,0,0,255,127,255,127]);
  assert.deepEqual(f.desktop.sent,['mic:request']); audio.message('ack');
  assert.match(f.get('indicator').textContent,/正在共享麦克风 → desktop.example:8443/);
  const late=f.nodes[0].port.onmessage; f.stop(); f.stop();
  late({data:new ArrayBuffer(960)}); audio.message('ready'); assert.equal(audio.sent.length,2);
  assert.deepEqual(f.desktop.sent,['mic:request','mic:stop']); f.stopped();
});
check('bounded worklet queue, socket backlog, unacknowledged window and watchdog',async f=>{
  const audio=await f.ready(); await f.frame(new Float32Array(480*10)); assert.equal(audio.sent.length,3);
  audio.bufferedAmount=4800; await f.frame(); assert.equal(audio.sent.length,3);
  audio.bufferedAmount=0; for(let i=0;i<20;i++) await f.frame(); assert.equal(audio.sent.length,11);
  f.runTimer(3500); f.stopped();
});
for (const [name,interrupt] of Object.entries({
  'audio disconnect':(f,a)=>a.close(), 'track ended':f=>f.tracks[0].onended(),
  'permission revoked':f=>{f.permission.state='denied';f.permission.onchange();},
  'device muted':f=>f.tracks[0].onmute(), 'plugin disabled':f=>f.policy(false),
  'worklet error':f=>f.nodes[0].onprocessorerror(), 'backend error':(f,a)=>a.message('backend-error'),
  'desktop lost and reconnected':f=>{f.desktop.close();f.runTimer(700);f.sockets.at(-1).open();},
  'monitor changed':f=>f.connectStream(1), 'page exit':f=>f.window.dispatchEvent(new f.window.Event('pagehide')),
  'hidden tab':f=>{Object.defineProperty(f.document,'hidden',{value:true});f.document.dispatchEvent(new f.window.Event('visibilitychange'));}
})) check(`${name}: cleanup and no resumption`,async f=>{
  const audio=await f.ready(); await f.frame(); audio.message('ack'); interrupt(f,audio);
  f.ticket(); f.policy(true); assert.equal(f.calls.length,1); f.stopped();
});
