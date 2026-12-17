// Run with node scripts/move-ab.mjs. No daemon, browser profile, devices or sockets.
import assert from 'node:assert/strict';
import streamCurtain from './stream-curtain.cjs';
import { readFileSync } from 'node:fs';
import { setTimeout as delay } from 'node:timers/promises';

const src = readFileSync(new URL('../crates/omnidesk-daemon/src/web_ui.rs', import.meta.url), 'utf8');
function part(start, end) {
  const i = src.indexOf(start), j = src.indexOf(end, i);
  assert(i >= 0 && j > i, start);
  return src.slice(i, j);
}
// Use the production input, decode, ACK, trace and present functions, not a reimplementation.
const make = new Function('params','ws','ctx','requestAnimationFrame','cancelAnimationFrame','curtain', `
  const window = {}, currentMon = 1, keys = {}, updateVirtualCursorDom = () => {};
  const canvas = {width:128, height:64, addEventListener:(k,f)=>keys[k]=f};
  const region = {blocked:()=>false, invalidate(){}, present(){}};
  const mic = {stop(){}};
  const clipSync = {pause(){}, resume(){}, keyDown:()=>false, keyUp:()=>false};
  let vcurX=0, vcurY=0;
  ${part('let imgData = null;', 'let serverRttMs')}
  ${part('function ensureCanvasSize', "window.addEventListener('blur', releaseAllInputs)")}
  ${part('function endStreamInputs', 'function connectStream')}
  ${part('function cancelScheduledMove', 'function clientToCanvas')}
  ${part("canvas.addEventListener('keydown'", '// Mobile Soft Keyboard')}
  return {sendMove,sendButton,sendScrollTicks,releaseAllInputs,keys,handleBinaryPacket,
    receiveTiming, samples, state:()=>[heldButtonsMask,heldKeys.size,moveDirty],
    pixels:()=>imgU32, close:()=>{const sock=ws, topbarEl={classList:{add(){}}}, isAuthenticated=false;
      ${part('sock.onclose =', 'sock.onmessage =')} sock.onclose();}};
`);

function setup(fast, trace=true) {
  let next=1, raf=new Map();
  const sent=[], canvas=new Uint32Array(128*64);
  const ws={readyState:1,send:b=>sent.push(typeof b==='string'?JSON.parse(b):new DataView(b.slice(0)))};
  const ctx={createImageData:(w,h)=>({data:new Uint8Array(w*h*4)}),
    putImageData(img,_,__,x,y,w,h){
      const data=new Uint32Array(img.data.buffer);
      for(let i=y;i<y+h;i++) canvas.set(data.subarray(i*128+x,i*128+x+w),i*128+x);
    }};
  const params=new URLSearchParams();
  if(fast) params.set('fastMove','1');
  if(trace) params.set('moveTiming','1');
  const curtain=streamCurtain(src);
  const client=make(params,ws,ctx,
    f=>{raf.set(++next,f);return next},id=>raf.delete(id),curtain);
  return {...client,ws,sent,canvas,curtain,tick(){const callbacks=raf;raf=new Map();for(const f of callbacks.values())f()}};
}

// Keyframe followed by alternating 64x64 solid deltas. RGB encodes a mock input marker.
function frame(seq, marker, reference) {
  const tiles=seq===1?[0,64]:[(seq%2)*64];
  const buf=new ArrayBuffer(24+tiles.length*15), v=new DataView(buf);
  v.setUint16(0,0x4d4f,true);v.setUint8(2,1);v.setUint8(3,+(seq===1));
  v.setUint16(6,tiles.length,true);v.setUint16(8,128,true);v.setUint16(10,64,true);v.setUint32(12,seq,true);
  let p=24;
  for(const x of tiles){
    v.setUint16(p,x,true);v.setUint16(p+4,64,true);v.setUint16(p+6,64,true);
    v.setUint8(p+8,4);v.setUint16(p+10,3,true);v.setUint8(p+12,marker);p+=15;
    for(let i=0;i<64;i++) reference.fill(0xff000000|marker,128*i+x,128*i+x+64);
  }
  return buf;
}

async function correctness(fast){
  const c=setup(fast,false), ev={key:'a',keyCode:65,preventDefault(){},stopPropagation(){this.stopped=true;}};
  c.sendMove(1,1);c.sendMove(2,2);c.sendButton(1,true);
  c.sendMove(3,3);c.sendScrollTicks(0,1);c.sendMove(4,4);c.keys.keydown(ev);
  assert.equal(ev.stopped,true);
  c.sendMove(5,5);c.releaseAllInputs();c.tick();
  const ops=c.sent.map(v=>v.type?`key${+v.pressed}`:v.getUint8(0)===1?`m${v.getInt32(4,true)}`:
    v.getUint8(0)===2?`b${v.getUint8(2)}`:'scroll');
  // Default RAF coalesces across wheel/key events. Only fastMove adds ordering barriers.
  assert.deepEqual(ops,fast ? ['m1','m2','b1','m3','scroll','m4','key1','m5','b0','key0']
                            : ['m2','b1','scroll','key1','b0','key0','m5']);
  assert(c.sent.every(v=>v.type||v.byteLength===16));
  c.sendButton(1,true);c.keys.keydown(ev);c.sendMove(6,6);c.sendMove(7,7);
  c.ws.readyState=3;c.close();const count=c.sent.length;
  if(c.curtain) assert.deepEqual(c.curtain.calls,['disconnect']);
  assert.deepEqual(c.state(),[0,0,false]);
  c.ws.readyState=1;
  await delay(30);c.tick();assert.equal(c.sent.length,count);assert.deepEqual(c.state(),[0,0,false]);
  const d=setup(fast), ref=new Uint32Array(8192);
  for(let i=1;i<=64;i++){
    d.handleBinaryPacket(frame(i,i,ref));assert.deepEqual(d.pixels(),ref);
    const ack=d.sent.pop();assert.equal(ack.getUint8(0),8);assert.equal(ack.getUint32(1,true),i);
    if(i%4===0){d.tick();assert.deepEqual(d.canvas,ref)}
  }
  d.sendMove(11,0);d.tick();d.handleBinaryPacket(frame(65,11,ref));d.tick();
  d.receiveTiming({id:1,seq:65});assert.equal(d.samples.length,1);
  d.receiveTiming({id:1,seq:65});assert.equal(d.samples.length,1);
}

async function run(fast, interval, n){
  const c=setup(fast),ref=new Uint32Array(8192);
  let seq=0,acks=0,draws=0,index=0,tick=1,dirty=false;
  function drain(){
    while(c.sent.length){
      const v=c.sent.shift();
      if(v.getUint8(0)===8){assert.equal(v.getUint32(1,true),++acks);continue}
      assert.equal(v.getUint8(0),1);const id=v.getUint32(16,true), marker=v.getInt32(4,true);
      assert.equal(id,++seq);
      c.handleBinaryPacket(frame(seq,marker,ref));c.receiveTiming({id,seq});dirty=true;
    }
  }
  const cpu=process.cpuUsage(), start=performance.now();
  const period=1000/60;
  // Independent real timers, with RAF callbacks snapshotted once per simulated refresh.
  const timer=setInterval(drain,1);
  try {
    while(index<n || dirty || c.samples.length===0 || performance.now()-start < n*interval+45){
      const now=performance.now()-start;
      assert(now<n*interval+500,'drain timeout');
      if(now>=tick*period){
        c.tick();tick=Math.floor(now/period)+1;
        if(dirty){assert.deepEqual(c.canvas,ref);draws++;dirty=false}
        drain();
      }
      if(index<n && now>=index*interval){c.sendMove(++index%128,0);drain()}
      const due=Math.min(tick*period,index<n?index*interval:Infinity);
      await delay(Math.max(1,Math.ceil(due-(performance.now()-start))));
    }
  } finally {clearInterval(timer)}
  const used=process.cpuUsage(cpu),wall=performance.now()-start;
  assert.equal(acks,seq);assert.equal(draws,c.samples.length);assert.equal(c.samples.at(-1).id,seq);
  assert.equal(ref[(seq%2)*64]&255,n%128);
  return {fast,n,seq,draws,wall,cpuMs:(used.user+used.system)/1000,rows:c.samples};
}

for(const fast of [false,true]) await correctness(fast);
console.log('PASS ordering, button/key release, disconnect, delta buffers, ACKs, late trace join');
for(const [interval,n] of (process.argv.includes('--check') ? [] : [[43,70],[4,350]])){
  const blocks=[];
  for(const fast of [false,true,true,false]) blocks.push(await run(fast,interval,n));
  for(const fast of [false,true]){
    const b=blocks.filter(x=>x.fast===fast),rows=b.flatMap(x=>x.rows),sum=k=>b.reduce((a,x)=>a+x[k],0);
    function stats(k){const a=rows.map(x=>x[k]).sort((x,y)=>x-y);return [.5,.95].map(p=>+a[Math.ceil(p*a.length)-1].toFixed(3))}
    console.log(JSON.stringify({interval,fast,events:sum('n'),sent:sum('seq'),draws:sum('draws'),
      wallMs:Math.round(sum('wall')),cpuMs:+sum('cpuMs').toFixed(2),cpuPct:+(100*sum('cpuMs')/sum('wall')).toFixed(3),
      dispatch:stats('dispatchMs'),canvas:stats('inputToCanvasMs'),raf:stats('rafWaitMs'),decode:stats('decodeMs')}));
  }
}
