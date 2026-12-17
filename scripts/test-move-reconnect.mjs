// Offline lifecycle test: real UI handlers with deterministic timers and mock sockets.
// Pass a pre-integration web_ui.rs as an argument to print its behavior too.
import assert from 'node:assert/strict';
import streamCurtain from './stream-curtain.cjs';
import {readFileSync} from 'node:fs';

function handlers(path) {
  const src = readFileSync(path, 'utf8');
  function part(from, to) {
    const i = src.indexOf(from), j = src.indexOf(to, i);
    assert(i >= 0 && j > i, from);
    return src.slice(i, j);
  }
  const make = new Function('curtain', 'params', 'WebSocket', 'setTimeout', 'clearTimeout',
    'requestAnimationFrame', 'cancelAnimationFrame', `
    const performance={now:()=>10}, location={protocol:'https:',host:'mock.invalid'};
    const document={getElementById:()=>({classList:{add(){},remove(){}}})};
    const keys={}, window={}, canvas={width:200,height:100,addEventListener:(k,f)=>keys[k]=f};
    const region={blocked:()=>false, invalidate(){}};
    const mic={stop(){}};
    const clipSync={pause(){}, resume(){}, keyDown:()=>false, keyUp:()=>false};
    let rafPresentId=0, dirtyBBox=null, dirtySmallRects=[], imgData=null, imgU32=null;
    const monitors=[], qualityTier=2, renderHudMonitors=()=>{}, renderDisplayPane=()=>{}, updateVirtualCursorDom=()=>{};
    let currentMon=1, vcurX=0, vcurY=0, isAuthenticated=true;
    ${part('let ws = null;', 'let isAuthenticated')}
    ${part('const ackBuf =', 'let rafPresentId =')}
    ${part('const inputBuf =', "window.addEventListener('blur', releaseAllInputs)")}
    ${part(src.includes('function endStreamInputs(') ? 'function endStreamInputs(' : 'function connectStream(', 'function clientToCanvas')}
    ${part("canvas.addEventListener('keydown'", '// Mobile Soft Keyboard')}
    return {connectStream,sendMove,sendButton,keys,releaseAllInputs,curtain,
      state:()=>[heldButtonsMask, heldKeys.size, moveDirty]};
  `);
  return (...args) => make(streamCurtain(src), ...args);
}

function trial(make, fast, timing) {
  const timers=new Map(), frames=new Map(), sockets=[];
  let id=0;
  class Socket {
    constructor(url) { this.url=url; this.readyState=0; this.events=[]; sockets.push(this); }
    open() { this.readyState=1; this.onopen(); }
    close() { this.readyState=3; this.onclose(); }
    send(msg) {
      assert.equal(this.readyState,1,'send on closed socket');
      if (typeof msg==='string') {
        const k=JSON.parse(msg); this.events.push(`k${k.code}:${+k.pressed}`);
      } else {
        const v=new DataView(msg);
        this.events.push(v.getUint8(0)===1 ? `m${v.getUint16(2,true)}` : `b${v.getUint8(1)}:${v.getUint8(2)}`);
      }
    }
  }
  const params=new URLSearchParams();
  if(fast) params.set('fastMove','1');
  if(timing) params.set('moveTiming','1');
  const ui=make(params,Socket,(fn,ms)=>{timers.set(++id,{fn,ms});return id},i=>timers.delete(i),
    fn=>{frames.set(++id,fn);return id},i=>frames.delete(i));
  function drain() {
    for (const [i,t] of timers) { assert(t.ms<=16); timers.delete(i); t.fn(); }
    for (const [i,fn] of frames) { frames.delete(i); fn(); }
  }
  function hold() {
    ui.sendButton(1,true); ui.sendButton(3,true);
    let stopped=0;
    for (const keyCode of [16,65,65]) ui.keys.keydown({keyCode,key:keyCode===16?'Shift':'a',preventDefault(){},stopPropagation(){stopped++;}});
    if (make === current) assert.equal(stopped,3);
    ui.sendMove(1,1); ui.sendMove(2,2);
    assert.deepEqual(ui.state(),[10,2,true]);
  }
  const releases=['b1:0','b3:0','k16:0','k65:0'];
  ui.connectStream(1);
  const first=sockets[0]; first.open(); hold();
  const n=first.events.length;
  first.close(); assert.equal(first.events.length,n);
  const closed=ui.state();
  // Authenticated auto-reconnect while RAF is suspended (e.g. background tab).
  const retries=[...timers].filter(([,t])=>t.ms===700);
  assert.equal(retries.length,1);
  const [i,retry]=retries[0]; timers.delete(i); retry.fn();
  const second=sockets[1]; second.open(); drain();
  assert.deepEqual(ui.state(),[0,0,false]);
  const afterRetry=second.events.slice();
  hold(); first.onclose(); assert.deepEqual(ui.state(),[10,2,true]);
  const start=second.events.length;
  ui.connectStream(2); // graceful monitor switch, old socket still writable
  assert.deepEqual(second.events.slice(start).filter(e=>!e.startsWith('m')),releases);
  const third=sockets[2]; third.open(); drain();
  const afterSwitch=third.events.slice();
  hold(); const beforeBlur=third.events.length;
  ui.releaseAllInputs(); ui.releaseAllInputs(); drain();
  assert.deepEqual(third.events.slice(beforeBlur).filter(e=>!e.startsWith('m')),releases);
  assert.deepEqual(ui.state(),[0,0,false]);
  assert.equal(timers.size,0);
  if (ui.curtain) {
    const open=['refresh','GET /api/plugins/curtain/status'];
    assert.deepEqual(ui.curtain.calls,['disconnect',...open,'disconnect','disconnect',...open,'disconnect',...open]);
  }
  return {closed,afterRetry,afterSwitch};
}

const current=handlers(new URL('../crates/omnidesk-daemon/src/web_ui.rs',import.meta.url));
const baseline=process.argv[2] && handlers(process.argv[2]);
for (const fast of [false,true]) for (const timing of [false,true]) {
  const before=baseline && trial(baseline,fast,timing);
  const after=trial(current,fast,timing);
  console.log(JSON.stringify({fast,timing,before,after}));
  assert.deepEqual(after,{closed:[0,0,false],afterRetry:[],afterSwitch:[]});
}
