// The stream tests extract only selected viewer functions. Load their actual
// curtain dependency separately so its poller and fetch never use the movement
// scheduler or the clipboard transport. Older comparison viewers have no hook.
const assert = require('node:assert/strict');
const vm = require('node:vm');

module.exports = function streamCurtain(source) {
  const start = source.indexOf('  const curtain = (() => {');
  if (start < 0) {
    assert.doesNotMatch(source, /\bcurtain\.(disconnect|refresh)\s*\(/);
    return undefined;
  }
  const end = source.indexOf('  async function togglePluginById', start);
  assert(end > start, 'missing end of viewer curtain controller');
  const calls = [];
  const controller = vm.runInNewContext(source.slice(start, end) + '\ncurtain', {
    AbortController, document: {getElementById: () => null, addEventListener() {}},
    renderQuickDock() {}, setInterval() {}, setTimeout() {}, clearTimeout() {},
    fetch(url, options) {
      calls.push(`${options.method || 'GET'} ${url}`);
      return {ok:true, json:() => ({id:'privacy.physical_curtain', ok:true,
        enabled:false, brightness:null, restore_needed:false, error:null})};
    }
  }, {timeout:1000});
  return {
    calls, label:controller.label,
    disconnect() { calls.push('disconnect'); return controller.disconnect(); },
    refresh() { calls.push('refresh'); return controller.refresh(); }
  };
};
