const {test} = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');
const source = fs.readFileSync('crates/omnidesk-daemon/src/web_ui.rs','utf8');
const start = source.indexOf('  const curtain =');
const end = source.indexOf('  async function togglePluginById',start);
assert(start >= 0 && end > start);
const id = 'privacy.physical_curtain';
const idle = {id,ok:true,enabled:false,error:null,brightness:null,restore_needed:false,restored:false};
const on = {...idle,enabled:true,brightness:0,restore_needed:true};
const off = {...idle,restored:true};
const partial = {...idle,ok:false,error:'restore_incomplete',restore_needed:true};
const tick = () => new Promise(resolve=>setImmediate(resolve));

function viewer() {
  const t = {posts:[],notes:[],status:idle,ws:{readyState:1}};
  t.ui = vm.runInNewContext(source.slice(start,end)+'\ncurtain', {
    ws:t.ws, document:{getElementById:()=>null,addEventListener(){}},
    setInterval(fn){t.poll=fn;},setTimeout,clearTimeout,AbortController,
    renderQuickDock(){},showToast(note){t.notes.push(note);},
    fetch(url,opts){
      if(url==='/api/plugins/curtain/status') return {ok:true,json:()=>t.status};
      t.posts.push(JSON.parse(opts.body).enabled);
      return {ok:true,json:()=>t.reply};
    }
  });
  return t;
}

test('disconnect cannot unlock an in-flight enable or lose its later restore obligation',async()=>{
  const t=viewer();let finish;
  t.reply=new Promise(resolve=>{finish=resolve;});
  const lost=t.ui.toggle();await tick();t.ws.readyState=3;t.ui.disconnect();
  t.ws.readyState=1;await t.ui.refresh(); // idle reply can precede the old write
  const duplicate=t.ui.toggle();await tick();
  t.status=on;finish(on);await Promise.all([lost,duplicate]);await tick();
  assert.deepEqual(t.posts,[true]);assert.deepEqual(t.notes,[]);
  assert.equal(t.ui.active(),true); // fresh status, never the stale toggle reply
  t.reply=off;await t.ui.toggle();assert.deepEqual(t.posts,[true,false]);
});

test('stale success after reconnect must defer to partial status',async()=>{
  const t=viewer();let finish;
  t.reply=new Promise(resolve=>{finish=resolve;});
  const lost=t.ui.toggle();await tick();t.ui.disconnect();t.status=partial;
  await t.ui.refresh();finish(on);await lost;await tick();
  assert.equal(t.ui.active(),false);assert.equal(t.ui.label(),'重试恢复');assert.deepEqual(t.notes,[]);
  t.reply=off;await t.ui.toggle();assert.deepEqual(t.posts,[true,false]);
});

test('contradictory dim acknowledgement cannot report success',async()=>{
  const t=viewer();t.reply={...on,restored:true};await t.ui.toggle();
  assert.equal(t.ui.active(),false);assert.doesNotMatch(t.notes.join(''),/已回读/);
  t.reply=off;await t.ui.toggle();assert.deepEqual(t.posts,[true,false]);
});

test('failed or incomplete restore cannot flip the next retry into a dim',async()=>{
  for(const reply of [{...partial,restore_needed:false}, {...off,restored:false,brightness:1}, {...off,enabled:true}]) {
    const t=viewer();t.reply=on;await t.ui.toggle();t.reply=reply;await t.ui.toggle();
    assert.equal(t.ui.label(),'重试恢复');assert.doesNotMatch(t.notes.at(-1),/已核实|已回读/);
    t.reply=off;await t.ui.toggle();assert.deepEqual(t.posts,[true,false,false]);
  }
});

test('late partial poll cannot undo a verified retry',async()=>{
  const t=viewer();t.reply=on;await t.ui.toggle();t.reply=partial;await t.ui.toggle();
  let release;t.status=new Promise(resolve=>{release=resolve;});const poll=t.ui.refresh();await tick();
  t.reply=off;await t.ui.toggle();release(partial);await poll;
  assert.equal(t.ui.label(),'暗屏');assert.deepEqual(t.posts,[true,false,false]);
});
