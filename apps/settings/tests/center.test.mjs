import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { runInThisContext } from "node:vm";
import { fileURLToPath } from "node:url";
import { renderToStaticMarkup } from "react-dom/server";
import { transformWithEsbuild } from "vite";

const require = createRequire(import.meta.url);
const file = new URL("../src/Center.tsx",import.meta.url);
const {code} = await transformWithEsbuild(readFileSync(file,"utf8"),"Center.tsx",{format:"cjs",jsx:"automatic"});
const mod = {exports:{}};
const load=runInThisContext("(function(require,module,exports){" + code + "\n})",{filename:fileURLToPath(file)});
load((id) => id.startsWith(".") || id.startsWith("@tauri") ? {} : require(id),mod,mod.exports);
const { isPage, networkName, level, ControlTiles } = mod.exports;
test("the notch is separate from the center tabs and accepts only known routes",()=>{
  for (const target of ["nook","nook-files","nook-media"]) {
    assert.equal(isPage(target),false);
    assert.equal(mod.exports.isNook(target),true);
  }
  for (const target of ["windows","settings","nook-other",null,["nook"]]) {
    assert.equal(mod.exports.isNook(target),false);
  }
});
test("panel navigation only accepts known targets",()=>{
  for (const page of ["control","notifications","windows","spaces","plugins"]) assert.ok(isPage(page));
  for (const page of ["settings","__proto__","home",null,["control"]]) assert.equal(isPage(page),false);
});
test("no fabricated loading readings and no overflows",()=>{
  assert.equal(level(null),"—");
  assert.equal(level(0),"0%");
  assert.equal(level(100),"100%");
  assert.equal(level(101),"—");
  assert.equal(level(-1),"—");
  assert.equal(level(NaN),"—");
  assert.equal(networkName("offline",true),"Нет сети");
  assert.equal(networkName("Wi-Fi",false),"Wi-Fi");
  assert.equal(networkName("local",false),"Local only");
  assert.equal(networkName("other",true),"—");
});
test("control tiles route to the system and show real, escaped labels",()=>{
  for (const ru of [true,false]){
    const invoked=[];
    const props = {ru, snapshot:{cpu:0,ram:78,down:"220 KB/s",up:"0 KB/s",battery:null,network:"Ethernet",plugins:["UTC 17:05", "<script>"]}, act:(k)=>invoked.push(k)};
    const tree=ControlTiles(props);
    const html=renderToStaticMarkup(tree);
    assert.ok(html.includes("Ethernet") && html.includes("220 KB/s") && html.includes("78%"));
    assert.ok(!html.includes("<script>"));
    assert.ok(html.includes("UTC 17:05"));
    assert.ok(!renderToStaticMarkup(ControlTiles({...props,snapshot:null})).includes("undefined"));
    function click(n){
      if(Array.isArray(n)) return n.forEach(click);
      if(!n?.props) return;
      if(n.type==="button") n.props.onClick();
      else click(n.props.children);
    }
    click(tree);
    assert.deepEqual(invoked.sort(),["bluetooth","display","focus","network","power","quick"]);
  }
});

function fixture(t) {
  const calls=[], state=[], refs=[], handlers={}, effects=[];
  let index=0, ref=0, refresh;
  const mocks={
    react:{
      ...require("react"),
      useState(initial){
        const i=index++;
        if (!(i in state)) state[i]=initial;
        return [state[i],x=>{state[i]=typeof x==="function"?x(state[i]):x;}];
      },
      useRef(initial){return refs[ref++]??={current:initial};},
      useEffect(cb){effects.push(cb);},
    },
    "@tauri-apps/api/window":{getCurrentWindow:()=>({close:async()=>calls.push(["closed"])})},
    "@tauri-apps/api/event":{listen:async(_,cb)=>{handlers.page=cb;return ()=>delete handlers.page;}},
    "@tauri-apps/api/core":{invoke:async(cmd,args)=>{
      calls.push([cmd,args]);
      switch(cmd){
        case "center_page":return "control";
        case "center_snapshot":return {cpu:51,ram:33,plugins:[],network:"Wi-Fi"};
        case "center_audio":return {percent:args.percent??44,muted:args.toggle};
        case "open_center":case "center_action":return;
        default:throw Error(cmd);
      }
    }},
    "./config":{loadConfig:async()=>({language:"ru"}),logError:()=>assert.fail},
    "./i18n":{resolveLanguage:lang=>lang},
    "./NotificationCenter":{NotificationCenter:"news"},
    "./Nook":{Nook:"nook"},
    "./brand":{PRODUCT:"DockTempo",CREDIT:"Powered by MacUniverse IT"},
    "./NookModules":{addNookFiles:async paths=>{calls.push(["shelf",paths]);return true;}},
    "@tauri-apps/api/webview":{getCurrentWebview:()=>({onDragDropEvent:async cb=>{
      handlers.drop=cb;
      return ()=>delete handlers.drop;
    }})},
    "./PluginCatalog":{PluginCatalog:"catalog"},
    "./Spaces":{Spaces:"spaces"},
  };
  const globals={window:globalThis.window,document:globalThis.document};
  globalThis.window={
    addEventListener:(name,cb)=>{handlers[name]=cb;},
    removeEventListener:name=>delete handlers[name],
    setTimeout(cb){refresh=cb;return 1;},
    clearTimeout(){refresh=undefined;},
  };
  globalThis.document={documentElement:{},hasFocus:()=>false,querySelector:()=>null};
  const module={exports:{}};
  load(id=>mocks[id]??require(id),module,module.exports);
  const cleanup=[];
  t.after(()=>{
    cleanup.forEach(cb=>cb?.());
    for (const [k,v] of Object.entries(globals)) {
      if (v===undefined) delete globalThis[k];
      else globalThis[k]=v;
    }
  });
  function* walk(n){
    if(Array.isArray(n)){for(const child of n) yield* walk(child);return;}
    if(!n?.props)return;
    yield n;
    if(typeof n.type==="function") yield* walk(n.type(n.props));
    else yield* walk(n.props.children);
  }
  const render=()=>{
    index=ref=effects.length=0;
    const nodes=[...walk(module.exports.Center())];
    for(const cb of effects.slice(cleanup.length)) cleanup.push(cb());
    return nodes;
  };
  const settle=async()=>{
    render();
    await new Promise(resolve=>setImmediate(resolve));
    render();
    await new Promise(resolve=>setImmediate(resolve));
  };
  return {calls,handlers,settle,refresh:()=>refresh(),find:fn=>render().find(fn)?.props};
}

test("the shelf opens on request, leaving the notch asks the host to resize",async t=>{
  const {handlers,calls,settle,find}=fixture(t);
  await settle();
  handlers.page({payload:"nook-files"});
  const panel=find(n=>n.type==="nook");
  assert.ok(panel.filesRequest>0);
  handlers.page({payload:"nook-media"});
  const music=find(n=>n.type==="nook");
  assert.ok(music.musicRequest>0);
  assert.equal(music.filesRequest,0);
  await panel.go("windows");
  assert.deepEqual(calls.at(-1),["open_center",{page:"windows"}]);
  handlers.page({payload:"control"});
  assert.equal(find(n=>n.type==="h1").children,"Пункт управления");
});

test("the switcher refreshes even on repeated navigation, Escape dismisses the panel",async t=>{
  const {handlers,calls,settle,find}=fixture(t);
  await settle();
  assert.equal(find(n=>n.type==="h1").children,"Пункт управления");
  handlers.page({payload:"windows"});
  assert.equal(find(n=>n.type==="spaces").mode,"windows");
  handlers.page({payload:"windows"});
  assert.equal(find(n=>n.props["data-panel"]==="windows")["aria-pressed"],true);
  handlers.page({payload:"bogus"});
  assert.equal(find(n=>n.type==="spaces").mode,"windows");
  find(n=>n.props["data-panel"]==="notifications").onClick();
  assert.equal(find(n=>n.type==="news").ru,true);
  find(n=>n.props["data-panel"]==="plugins").onClick();
  assert.equal(find(n=>n.type==="catalog").ru,true);
  handlers.keydown({key:"Escape",defaultPrevented:true});
  assert.notEqual(calls.at(-1)[0],"closed");
  handlers.keydown({key:"Escape"});
  assert.equal(calls.at(-1)[0],"closed");
});

test("polling reads output and only a committed slider change sets volume",async t=>{
  const {find,calls,settle,refresh}=fixture(t);
  await settle();
  const slider=()=>find(n=>n.type==="input");
  assert.equal(slider().value,44);
  const event={currentTarget:{valueAsNumber:57}};
  slider().onPointerUp(event);
  assert.equal(calls.filter(([cmd])=>cmd==="center_audio").length,1);
  slider().onChange(event);
  await refresh();
  assert.equal(slider().value,57);
  slider().onPointerUp(event);
  await settle();
  assert.deepEqual(calls.at(-1),["center_audio",{percent:57,toggle:false}]);
  await find(n=>n.props["aria-label"]==="Выключить звук").onClick();
  assert.deepEqual(calls.at(-1),["center_audio",{percent:null,toggle:true}]);
  await find(n=>n.props["data-action"]==="display").onClick();
  await settle();
  assert.deepEqual(calls.slice(-2),[["center_action",{action:"display"}],["closed"]]);
});
