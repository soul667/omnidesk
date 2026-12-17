// Node only: run the actual inline dock and Plugins handlers with fake DOM and fetch.
const fs = require('node:fs');
const vm = require('node:vm');
const assert = require('node:assert/strict');
const source = fs.readFileSync('crates/omnidesk-daemon/src/web_ui.rs', 'utf8');
const baseline = process.argv.includes('--baseline');
const id = 'privacy.physical_curtain';
const on = {id, enabled:true, ok:true, brightness:0, restore_needed:true, error:null};
const off = {...on, enabled:false, brightness:1, restore_needed:false};
const fail = {...off, ok:false, brightness:null, error:'unsupported'};
const tick = () => new Promise(resolve => setImmediate(resolve));
function between(a,b) {
  const start = source.indexOf(a), end = source.indexOf(b,start);
  assert(start >= 0 && end > start);
  return source.slice(start,end);
}
const code = between(baseline ? '  async function togglePluginById' : '  const curtain =', "  document.getElementById('btn-snap-png')")
  + 'const QUICK_CATALOG = [' + between("    {\n      id: 'curtain',", "    {\n      id: 'show_desktop',") + '];\n'
  + between('  function renderQuickDock()', '  function updateQuickPickerPins()')
  + between('  async function refreshPlugins()', '  // Optional Single-Line AI Assist')
  + 'renderQuickDock();globalThis.api={refreshPlugins,' + (baseline ? '' : 'curtain') + '};';

function setup() {
  const t = {posts:[], messages:[], status:off, result:on};
  const dock = {appendChild(b){ t.button=b; }};
  const wrap = {appendChild(row){ t.box=row.querySelector('input'); }};
  const document = {
    addEventListener(name,fn){ t.visibility=fn; },
    body:{classList:{contains:()=>false}},
    getElementById(key){ return key==='plugin-list' ? wrap : t.box; },
    createElement(){
      const input={closest:()=>row}, title={};
      const row={dataset:{},setAttribute(){},querySelector(s){return s==='input'?input:title;}};
      return row;
    }
  };
  const ctx={document, setInterval(fn){ t.poll=fn; }, setTimeout,clearTimeout,AbortController,
    qdItemsEl:dock, applyQuickDockPosition(){}, quickDockPrefs:{items:['curtain']},
    ws:null, pluginEnabledMap:{}, PLUGIN_TO_QUICK_ID:{[id]:'curtain'},
    mic:{id:'audio.remote_microphone',policy(){}},
    clipSync:{version:()=>1,isSetting:()=>false, applyPlugin(p){ctx.pluginEnabledMap[id]=p.enabled;}},
    shortPluginLabel:()=>'',refreshTransferredFiles(){},refreshImeStatus(){},showToast:m=>t.messages.push(m),
    async fetch(url,opts){
      if(url==='/api/plugins') return {json:()=>({plugins:[{id,enabled:true}]})};
      if(url==='/api/plugins/curtain/status') return {ok:true,json:()=>t.status};
      assert.equal(url,`/api/plugins/${id}/toggle`);
      t.posts.push(JSON.parse(opts.body).enabled);
      if(t.result==='offline') throw Error('offline');
      return {ok:t.result!=='http-error',json:()=>t.result};
    }};
  vm.runInNewContext(code,ctx);
  return Object.assign(t,ctx.api);
}

(async()=>{
  if(baseline){
    const t=setup();t.result=fail;await t.button.onclick();
    assert.match(t.messages[0],/已黑屏/); assert.match(t.button.innerHTML,/已黑/);
    const p=setup();p.result=fail;await p.refreshPlugins();
    p.box.checked=true; await p.box.onchange({target:p.box});
    assert.match(p.button.innerHTML,/已黑/);
    console.log('baseline false success reproduced: dock and checkbox');return;
  }
  for(const result of [fail,{...on,ok:false},{...on,brightness:null}, {id,ok:true,enabled:true},null,'http-error','offline']) {
    const t=setup(); t.result=result; await t.button.onclick();
    assert(!t.curtain.active()); assert(!t.messages.some(m=>/已回读|已黑/.test(m)));
    assert.doesNotMatch(t.button.innerHTML,/已调暗|已黑/);
  }
  console.log('PASS dock: unsupported, rejected, missing readback, legacy, null, HTTP and network errors');
  const t=setup(); await t.refreshPlugins(); await tick();
  assert.equal(t.box.checked,false); // enabled metadata alone cannot activate it
  let resolve; t.result=new Promise(r=>{resolve=r;});
  t.box.checked=true; const pending=t.box.onchange({target:t.box}); await tick();
  assert.equal(t.box.checked,false);assert(t.box.disabled);assert.equal(t.messages.length,0);
  await t.button.onclick();assert.deepEqual(t.posts,[true]);resolve(on);await pending;
  assert(t.box.checked && t.curtain.active());assert.match(t.messages.pop(),/亮度 0/);
  t.result={...fail,error:'unverified',restore_needed:true};await t.button.onclick();
  assert(!t.box.checked && t.box.indeterminate);assert.doesNotMatch(t.messages.pop(),/已回读/);
  t.result=off;await t.box.onchange({target:t.box});assert.deepEqual(t.posts,[true,false,false]);
  assert.match(t.messages.pop(),/亮度 1/);assert(!t.box.checked && !t.box.indeterminate);
  console.log('PASS panel/dock: policy-only metadata, pending, duplicate click, verified dim, failed restore and retry');
  t.result=fail; t.box.checked=true;await t.box.onchange({target:t.box});
  assert(!t.box.checked);assert.match(t.messages.pop(),/不支持/);
  t.status=new Promise(r=>{resolve=r;});const stale=t.curtain.refresh();await tick();
  await t.button.onclick();resolve(on);await stale;assert(!t.curtain.active());
  t.result=new Promise(r=>{resolve=r;});const lost=t.button.onclick();await tick();
  t.curtain.disconnect();resolve(on);await lost;assert(!t.curtain.active());
  t.status=on;await t.curtain.refresh();assert(t.curtain.active());
  t.status=fail;await t.curtain.refresh();assert(!t.curtain.active());
  console.log('PASS rejection, stale status, disconnect during request, reconnect and status invalidation');
  const m=setup();await m.button.onclick();
  m.result={...fail,restored:false,error:'restore_incomplete',restore_needed:true};
  await m.button.onclick();assert.match(m.messages.pop(),/再次点击尝试恢复/);
  assert.match(m.button.innerHTML,/重试恢复/);
  m.result={...off,restored:true,brightness:null};await m.button.onclick();
  assert.deepEqual(m.posts,[true,false,false]);assert.match(m.messages.pop(),/各输出恢复原始亮度/);
  for (const invalid of [{...off,restored:false},{...off,brightness:null},{...off,restored:true,restore_needed:true}]) {
    const q=setup();await q.button.onclick();q.result=invalid;await q.button.onclick();
    assert.doesNotMatch(q.messages.pop(),/已回读|已核实/);
  }
  console.log('PASS per-output restoration, partial restore retry, absent or inconsistent confirmation');
})().catch(e=>{console.error(e);process.exitCode=1;});
