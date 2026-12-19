import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { runInThisContext } from "node:vm";
import { fileURLToPath } from "node:url";
import { transformWithEsbuild } from "vite";
import * as React from "react";

const require = createRequire(import.meta.url);
const file = fileURLToPath(new URL("../src/Nook.tsx", import.meta.url));
const { code } = await transformWithEsbuild(readFileSync(file, "utf8"), file, {
  format: "cjs", jsx: "automatic",
});
const load = runInThisContext("(function(require,module,exports){" + code + "\n})", { filename: file });
function instance(mocks = {}) {
  const mod = { exports: {} };
  const imports = { "./NookModules": { NookFiles: "files", NookMedia: "media" },
    "./brand":{PRODUCT:"DockTempo",CREDIT:"Powered by MacUniverse IT"},
    "./Spectrum":{Spectrum:"spectrum"}, ...mocks };
  load(id => imports[id] ?? require(id), mod, mod.exports);
  return mod.exports;
}
const { parsePrefs, moveModule, toggleModule, secondsLeft, playPause } = instance();

test("saved modules are a complete, unique order, with at least one visible tab", () => {
  const defaults = parsePrefs(null);
  assert.deepEqual(defaults, parsePrefs("<garbage>"));
  assert.deepEqual(defaults.order, ["home", "media", "files", "timer", "note"]);
  const reading = parsePrefs(JSON.stringify({
    order: ["note", "note", "iamnotamodule", "timer"],
    hidden: ["files", "timer", "timer", false], active: "timer", note: "x".repeat(9000),
    timer: { duration: -11, remaining: 10000000, deadline: 9e15 },
  }));
  assert.deepEqual(reading.order, ["note", "timer", "home", "media", "files"]);
  assert.deepEqual(reading.hidden, ["timer", "files"]);
  assert.equal(reading.active, "note");
  assert.equal(reading.note.length, 2000);
  assert.deepEqual(reading.timer, defaults.timer);
  assert.deepEqual(parsePrefs(JSON.stringify({ hidden: defaults.order })).hidden, []);
  assert.deepEqual(parsePrefs(JSON.stringify({ hidden: "note", active: "__proto__" })), defaults);
});

test("reordering and hiding never mutate the original or strand the current tab", () => {
  const prefs = parsePrefs(null);
  const updated = moveModule(prefs, "home", 1);
  assert.deepEqual(updated.order.slice(0, 2), ["media", "home"]);
  assert.equal(prefs.order[0], "home");
  assert.deepEqual(moveModule(updated, "home", -1), prefs);
  assert.deepEqual(moveModule(prefs, "home", -1), prefs);
  const next = toggleModule(updated, "home");
  assert.equal(next.active, "media");
  assert.deepEqual(toggleModule(next, "home").hidden, []);
  const single = ["media", "timer", "note"].reduce(toggleModule, next);
  assert.deepEqual(toggleModule(single, "files"), single);
});

test("a persisted timer uses wall time, pauses, survives restarts and restarts after expiry", () => {
  const now = Date.now();
  const timer = parsePrefs(null).timer;
  const running = playPause(timer, now);
  assert.equal(secondsLeft(running, now), 1500);
  const reopened = parsePrefs(JSON.stringify({ timer: running })).timer;
  assert.equal(secondsLeft(reopened, now + 20100), 1480);
  const paused = playPause(reopened, now + 20100);
  assert.equal(secondsLeft(paused, now + 9000000), 1480);
  const resumed = playPause(paused, now + 9000000);
  assert.equal(secondsLeft(resumed, now + 100000000), 0);
  assert.equal(secondsLeft(playPause(resumed, now + 100000000), now + 100000000), 1500);
  assert.equal(secondsLeft(running, now - 9000000), 1500);
});

function* elements(node) {
  if (Array.isArray(node)) {
    for (const child of node) yield* elements(child);
  } else if (React.isValidElement(node)) {
    yield node;
    if (typeof node.type === "function") yield* elements(node.type(node.props));
    else yield* elements(node.props.children);
  }
}

function fixture(t, { ru = false, fail = false, initial = null, files=0, music=0 } = {}) {
  const actions = [], states = [], effects = [], cleanups = [];
  let i, tree, interval, data = initial, request = files;
  const saved = globalThis.window;
  globalThis.window = {
    localStorage: {
      getItem() { if (fail) throw Error(); return data; },
      setItem(_, value) { if (fail) throw Error(); data = value; },
    },
    setInterval(fn) { interval = fn; return 1; },
    clearInterval() { interval = null; },
  };
  t.after(() => {
    cleanups.forEach(fn => fn?.());
    assert.equal(interval, null);
    if (saved === undefined) delete globalThis.window;
    else globalThis.window = saved;
  });
  const hooks = {
    ...React,
    useState(value) {
      const n = i++;
      if (!(n in states)) states[n] = typeof value === "function" ? value() : value;
      return [states[n], v => { states[n] = typeof v === "function" ? v(states[n]) : v; }];
    },
    useEffect(effect, deps) { effects.push({ effect, deps }); },
  };
  const { Nook } = instance({
    react: hooks,
    "@tauri-apps/api/core": { invoke: async cmd => { if (fail) throw Error(); actions.push(cmd); } },
  });
  const props = { ru, go: page => actions.push(page), close: () => actions.push("closed") };
  const last = [];
  function render() {
    i = effects.length = 0;
    tree = [...elements(Nook({ ...props, filesRequest: request, musicRequest:music }))];
    effects.forEach(({ effect, deps }, n) => {
      if (last[n] && deps?.every((d, j) => Object.is(d, last[n][j]))) return;
      last[n] = deps;
      cleanups[n]?.();
      cleanups[n] = effect();
    });
  }
  render();
  const firstRender=tree;
  const find = match => {
    render();
    const item = tree.find(match);
    assert.ok(item, "Expected " + String(match));
    return item.props;
  };
  return {
    actions, find, firstRender, data: () => parsePrefs(data),
    click(label) {
      const item = find(n => n.props["aria-label"] === label || n.props.children === label);
      assert.ok(!item.disabled);
      return item.onClick();
    },
    drop() { request++; render(); },
    tick() { interval(); },
  };
}

test("native file hover never mounts the remembered spectrum, even on first paint",t=>{
  const ui=fixture(t,{initial:JSON.stringify({active:"media"}),files:1});
  assert.ok(ui.firstRender.some(n=>n.type==="files"));
  assert.ok(!ui.firstRender.some(n=>n.type==="spectrum"));
});
test("native media route opens the spectrum without changing a saved tab",t=>{
  const ui=fixture(t,{music:1});
  assert.ok(ui.firstRender.some(n=>n.type==="spectrum"));
  assert.equal(ui.data().active,"home");
});

test("the shelf routes local actions and keeps drafts, clocks and layouts between visits", async t => {
  const ui = fixture(t);
  await ui.click("Mission Control");
  for (const label of ["Windows", "Control Center", "Notifications", "Plugins", "Settings", "Close"]) ui.click(label);
  assert.deepEqual(ui.actions, ["open_mission_control", "windows", "control", "notifications", "plugins", "settings", "closed"]);
  ui.click("Show UTC");
  assert.equal(ui.data().utc, true);
  ui.click("Media");
  ui.find(n => n.type === "media");
  ui.click("Note");
  ui.find(n => n.type === "textarea").onChange({ currentTarget: { value: "<b>Save & keep</b>" } });
  assert.equal(ui.data().note, "<b>Save & keep</b>");
  ui.click("Customize");
  ui.click("Move Note up");
  ui.click("Hide Files");
  assert.equal(ui.data().order[3], "note");
  assert.deepEqual(ui.data().hidden, ["files"]);
  ui.click("Done");
  ui.drop();
  ui.find(n => n.type === "files");
  ui.click("Files");
  assert.equal(ui.data().active, "note");
  assert.deepEqual(ui.data().hidden, ["files"]);
  ui.click("Timer");
  ui.click("15 min");
  ui.click("Start");
  ui.tick();
  assert.ok(ui.data().timer.deadline > Date.now());
  ui.click("Pause");
  ui.click("Reset");
  assert.equal(ui.data().timer.remaining, 900);
  assert.equal(ui.data().timer.deadline, null);
});

test("blocked storage and a failed native action surface errors in Russian", async t => {
  const ui = fixture(t, { ru: true, fail: true });
  await ui.click("Mission Control");
  assert.match(ui.find(n => n.props.role === "alert").children, /открыть/);
  ui.click("Заметка");
  ui.find(n => n.type === "textarea").onChange({ currentTarget: { value: "Локально" } });
  assert.match(ui.find(n => n.props.role === "alert").children, /сохран/);
});
