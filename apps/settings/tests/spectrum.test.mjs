import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { runInThisContext } from 'node:vm';
import { fileURLToPath } from 'node:url';
import { transformWithEsbuild } from 'vite';
import { renderToStaticMarkup } from "react-dom/server";

const require = createRequire(import.meta.url);
const file = new URL("../src/Spectrum.tsx",import.meta.url);
const {code} = await transformWithEsbuild(readFileSync(file,"utf8"),"Spectrum.tsx",{format:"cjs",jsx:"automatic"});
const load=runInThisContext("(function(require,module,exports){" + code + "\n})",{filename:fileURLToPath(file)});
function instance(mocks={}) {
  const mod={exports:{}};
  load(id=>mocks[id]??require(id),mod,mod.exports);
  return mod.exports;
}
const {reading,styleName,Trace} = instance();
const silence=Array(24).fill(0);
test('accepts only a well formed acoustic snapshot',()=>{
  const ready={status:'ready',bands:silence};
  assert.deepEqual(reading(ready),ready);
  for(const entry of [null,undefined,{},[],{status:'other'}, {...ready,bands:[33]},...[-1,256,1.3,NaN,"2"].map(n=>({...ready,bands:[n,...silence.slice(1)]}))]){
    assert.equal(reading(entry).status,'unavailable');
  }
  assert.equal(reading({status:'off',bands:silence}).status,'off');
});
test('all views work at zero and maximum, no synthetic movement',()=>{
  assert.equal(styleName("__proto__"),"bars");
  for (const style of ['bars','ribbon','mirror']) {
    assert.equal(styleName(style),style);
    const render=bands=>renderToStaticMarkup(Trace({style,bands}));
    const silent=render(silence);
    assert.equal(silent,render(silence));
    assert.doesNotMatch(silent,/NaN|Infinity|undefined|<animate/);
    const sample=render(silence.map((_,i)=>i===8?255:50));
    assert.notEqual(sample,silent);
    if(style==='bars') assert.equal((sample.match(/<rect /g)||[]).length,24);
  }
});
test('the panel stops polling when disposed, even after an outstanding IPC',async t=>{
  const timers=[],states=[],calls=[];
  let dispose,finish;
  const prior=globalThis.window;
  globalThis.window={localStorage:{getItem:()=>null,setItem(){}},
    matchMedia:()=>({matches:false}),setTimeout:cb=>timers.push(cb),clearTimeout:()=>timers.pop()};
  t.after(()=>{globalThis.window=prior;});
  const ui=instance({
    react:{...require("react"),useState:init=>[typeof init==="function"?init():init,v=>states.push(v)],useEffect:cb=>{dispose=cb();}},
    "@tauri-apps/api/core":{invoke:cmd=>{calls.push(cmd);return new Promise(done=>{finish=done;});}},
  });
  const node=ui.Spectrum({ru:true,children:null});
  assert.ok(node);
  assert.deepEqual(calls,['spectrum_frame']);
  finish({status:'ready',bands:silence});
  await new Promise(resolve=>setImmediate(resolve));
  assert.equal(timers.length,1);
  timers.shift()();
  const before=states.length;
  dispose();
  finish({status:'ready',bands:silence});
  await new Promise(resolve=>setImmediate(resolve));
  assert.equal(timers.length,0);
  assert.equal(states.length,before);
});
