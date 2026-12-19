import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { runInThisContext } from "node:vm";
import * as React from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { transformWithEsbuild } from "vite";

const require = createRequire(import.meta.url);
const originalWindow = globalThis.window;
const file = fileURLToPath(new URL("../src/NookModules.tsx", import.meta.url));
const { code } = await transformWithEsbuild(readFileSync(file, "utf8"), file, {
  format: "cjs", jsx: "automatic",
});
const load = runInThisContext("(function(require,module,exports){" + code + "\n})", { filename: file });
const settle = () => new Promise(resolve => setImmediate(resolve));
const first = "C:\\Notes\\Draft.rtf";
const second = "D:\\Music\\Track.ogg";
const song = {
  title: "Slow <B> & fast", artist: "Nina", playing: true, cover: "data:image/png;base64,QUJD",
};

function* children(node) {
  if (Array.isArray(node)) {
    for (const child of node) yield* children(child);
  } else if (React.isValidElement(node)) {
    yield node;
    if (typeof node.type === "function") yield* children(node.type(node.props));
    else yield* children(node.props.children);
  }
}

async function fixture(t, component, options = {}) {
  const calls = [], refs = [], state = [], effects = [];
  const intervals = new Set(), timeouts = new Set();
  const storage = options.storage ?? new Map();
  const host = Object.assign(new EventTarget(), {
    localStorage: {
      getItem: key => options.raw ?? storage.get(key) ?? null,
      setItem(key, value) {
        if (options.noSave) throw Error("not available");
        storage.set(key, value);
      },
    },
    setInterval(fn) { intervals.add(fn); return fn; },
    clearInterval(fn) { intervals.delete(fn); },
    setTimeout(fn) { timeouts.add(fn); return fn; },
    clearTimeout(fn) { timeouts.delete(fn); },
  });
  globalThis.window = host;
  const handlers = {
    nook_validate: ({paths}) => paths,
    nook_media: () => song,
    nook_pick: () => [],
    nook_copy: () => {},
    nook_reveal: () => {},
    ...options.handlers,
  };
  let s, r;
  const deps = {
    react: {
      ...React,
      useState(initial) {
        const i = s++;
        if (!(i in state)) state[i] = typeof initial === "function" ? initial() : initial;
        return [state[i], next => {
          state[i] = typeof next === "function" ? next(state[i]) : next;
        }];
      },
      useRef(initial) { return refs[r++] ??= { current: initial }; },
      useEffect(fn) { effects.push(fn); },
    },
    "@tauri-apps/api/core": {
      async invoke(cmd, args) {
        calls.push([cmd, args]);
        assert.ok(Object.hasOwn(handlers, cmd),cmd);
        return handlers[cmd](args);
      },
    },
  };
  const mod = {exports:{}};
  load(id => deps[id] ?? require(id), mod, mod.exports);
  function render() {
    s = r = effects.length = 0;
    return mod.exports[component]({ ru: options.ru ?? false });
  }
  render();
  const cleanups = effects.map(fn => fn());
  t.after(async () => {
    globalThis.window = host;
    cleanups.forEach(fn => fn?.());
    await settle();
    globalThis.window = originalWindow;
    assert.equal(intervals.size + timeouts.size, 0);
  });
  await settle();
  return {
    add: mod.exports.addNookFiles,
    calls, storage, handlers,
    render,
    html: () => renderToStaticMarkup(render()),
    expire: () => { for (const fn of [...timeouts]) { timeouts.delete(fn); fn(); } },
    poll: async () => { for (const fn of [...intervals]) fn(); await settle(); },
    async click(label) {
      const match = [...children(render())].find(el => el.type === "button" &&
        (el.props["aria-label"] === label || el.props.children === label));
      assert.ok(match, "Missing " + label);
      assert.ok(!match.props.disabled);
      match.props.onClick();
      await settle();
    },
  };
}

test("shelf keeps the first twelve valid, unique files, including across webviews", async t => {
  const shelf = await fixture(t,"NookFiles");
  const input = [first, first.toLowerCase(), "D:/Music/Track.ogg",
    ...Array.from({length:15}, (_,i) => "C:\\temp\\"+i+".txt")];
  assert.equal(await shelf.add(input),true);
  assert.equal(shelf.calls.at(-1)[1].paths.length,17);
  assert.match(shelf.html(),/Some files were skipped/);
  assert.deepEqual(JSON.parse([...shelf.storage.values()][0]),
    [first,second,...input.slice(3,13)]);
  assert.match(shelf.html(), /Draft\.rtf/);
  const reopened = await fixture(t,"NookFiles",{storage:shelf.storage});
  assert.match(reopened.html(),/Track\.ogg/);
  await reopened.add([second]);
  const saved = JSON.parse([...shelf.storage.values()][0]);
  assert.equal(saved[0],second);
  assert.equal(saved.length,12);
});

test("the native validator sees up to 32 candidates before the shelf limit applies",async t=>{
  const ui=await fixture(t,"NookFiles",{handlers:{
    nook_validate:({paths})=>paths.filter(path=>path.endsWith(".rtf")),
  }});
  const folders=Array.from({length:31},(_,i)=>"D:/folder"+i);
  assert.equal(await ui.add([...folders,first,second]),true);
  assert.equal(ui.calls.at(-1)[1].paths.length,32);
  assert.deepEqual(JSON.parse([...ui.storage.values()][0]),[first]);
  assert.match(ui.html(),/Some files were skipped/);
});

test("bad storage, devices, URLs, network paths and alternate streams never reach the host", async t => {
  const shelf = await fixture(t,"NookFiles",{raw:"bad JSON"});
  const bad = ["file:///C:/test", "https://example.com", "\\\\host\\x", "\\\\?\\C:\\path", "relative",
    "C:\\tmp\\..\\x", "C:\\a:stream", "D:\\nul.txt", "C:\\dir.", "C:\\dir\\", "C:\\a\u202eb.txt", 1, null];
  assert.equal(await shelf.add(bad),false);
  assert.equal(shelf.calls.filter(([cmd])=>cmd==="nook_validate").length,0);
  assert.match(shelf.html(),/role="alert"/);
  shelf.handlers.nook_validate = () => [];
  assert.equal(await shelf.add([first]),false);
  assert.doesNotMatch(shelf.html(),/Draft\.rtf/);
  shelf.handlers.nook_validate = () => Promise.reject("host error");
  assert.equal(await shelf.add([first]),false);
  assert.doesNotMatch(shelf.html(),/host error/);
});

test("open picker, copy an actual file reference, reveal on demand and unlink", async t => {
  let choose;
  const ui = await fixture(t,"NookFiles",{handlers:{nook_pick:()=>new Promise(resolve=>{choose=resolve;})}});
  await ui.click("Add files");
  assert.match(ui.html(),/data-picking="true"/);
  choose([first]);
  await settle();
  assert.match(ui.html(),/Draft\.rtf/);
  assert.ok(!ui.calls.some(([cmd])=>cmd==="nook_reveal"));
  await ui.click("Copy file — Draft.rtf");
  assert.deepEqual(ui.calls.at(-1),["nook_copy",{path:first}]);
  ui.expire();
  await ui.click("Show in Explorer — Draft.rtf");
  assert.deepEqual(ui.calls.at(-1),["nook_reveal",{path:first}]);
  const count = ui.calls.length;
  await ui.click("Remove from shelf — Draft.rtf");
  assert.equal(ui.calls.length,count);
  assert.doesNotMatch(ui.html(),/Draft\.rtf/);
});

test("native drops update the mounted shelf and unavailable storage stays usable", async t => {
  const ui = await fixture(t,"NookFiles",{ru:true,noSave:true,handlers:{
    nook_copy:()=>Promise.reject("path hidden"),
  }});
  await ui.add([first]);
  assert.match(ui.html(),/Draft\.rtf/);
  assert.match(ui.html(),/сеанс/);
  await ui.add([second]);
  assert.match(ui.html(),/Track\.ogg/);
  await ui.click("Скопировать файл — Track.ogg");
  assert.match(ui.html(),/role="alert"/);
  assert.doesNotMatch(ui.html(),/path hidden/);
});

test("a transport action wins over a stale read and the artwork is local only", async t => {
  let release, reads=0;
  const ui = await fixture(t,"NookMedia",{handlers:{
    nook_media:({action})=>{
      if (action==="read" && ++reads===2) return new Promise(resolve=>{release=resolve;});
      return action==="play-pause" ? {...song,playing:false,cover:"https://example.com/album.jpg"}:song;
    },
  }});
  assert.match(ui.html(),/Slow &lt;B&gt; &amp; fast/);
  assert.match(ui.html(),/data:image\/png;base64/);
  await ui.poll();
  await ui.click("Pause");
  release(song);
  await settle();
  assert.match(ui.html(),/aria-label="Play"/);
  assert.doesNotMatch(ui.html(),/https:/);
  await ui.click("Previous track");
  await ui.click("Next track");
  assert.deepEqual(ui.calls.map(([,args])=>args.action),["read","read","play-pause","previous","next"]);
});

test("missing and failed media sessions recover on the next poll", async t => {
  const ui = await fixture(t,"NookMedia",{ru:true,handlers:{nook_media:()=>null}});
  assert.doesNotMatch(ui.html(),/Nina/);
  ui.handlers.nook_media=()=>Promise.reject("private title");
  await ui.poll();
  assert.match(ui.html(),/role="alert"/);
  assert.doesNotMatch(ui.html(),/private title/);
  ui.handlers.nook_media=()=>song;
  await ui.poll();
  assert.match(ui.html(),/Nina/);
  ui.handlers.nook_media=()=>Promise.reject("unsupported");
  await ui.click("Пауза");
  assert.match(ui.html(),/role="alert"/);
});
