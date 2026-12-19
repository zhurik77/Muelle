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
async function compile(name) {
  const file = fileURLToPath(new URL("../src/" + name + ".tsx", import.meta.url));
  const { code } = await transformWithEsbuild(readFileSync(file, "utf8"), file, {
    format: "cjs", jsx: "automatic",
  });
  return (resolve) => {
    const module = { exports: {} };
    runInThisContext("(function(require,module,exports){" + code + "\n})", { filename: file })(
      resolve, module, module.exports,
    );
    return module.exports;
  };
}
const controls = (await compile("controls"))(require);
const catalog = await compile("PluginCatalog");
const clock = {
  id: "clock.json", label: "UTC", installed: true, enabled: true,
  kind: "clock", value: "UTC 17:05", status: "ready",
};
const fast = {
  id: "fastllm", label: "FastLLM", installed: false, enabled: false,
  kind: "fastllm", value: null, status: "available",
};
const initial = { enabled: true, items: [clock, fast] };
const settle = async () => { for (let i = 0; i < 10; i++) await Promise.resolve(); };

function* elements(node) {
  if (Array.isArray(node)) { for (const child of node) yield* elements(child); }
  else if (React.isValidElement(node)) {
    yield node;
    if (typeof node.type === "function") yield* elements(node.type(node.props));
    else yield* elements(node.props.children);
  }
}

async function fixture(t, invoke, ru = true) {
  const state = [], refs = [], calls = [], timers = new Set(), effects = [];
  let index, ref;
  const previous = globalThis.window;
  globalThis.window = {
    setInterval(callback) { timers.add(callback); return callback; },
    clearInterval(id) { timers.delete(id); },
    addEventListener() {}, removeEventListener() {},
  };
  const mocks = {
    react: {
      ...React,
      useState(value) {
        const key = index++;
        if (!(key in state)) state[key] = value;
        return [state[key], (next) => {
          state[key] = typeof next === "function" ? next(state[key]) : next;
        }];
      },
      useEffect(effect) { effects.push(effect); },
      useCallback(callback) { return callback; },
      useRef(value) { return refs[ref++] ??= { current: value }; },
    },
    "./controls": controls,
    "./config": {
      openPlugins: async () => { calls.push("open"); },
      saveConfig: async (patch) => { calls.push(patch); return patch; },
    },
    "@tauri-apps/api/core": {
      invoke: async (command, args) => { calls.push([command, args]); return invoke(command, args); },
    },
  };
  const { PluginCatalog } = catalog((name) => mocks[name] ?? require(name));
  const render = () => { index = ref = 0; return PluginCatalog({ ru }); };
  render();
  const cleanups = effects.map((effect) => effect());
  t.after(() => {
    for (const cleanup of cleanups) cleanup?.();
    globalThis.window = previous;
    assert.equal(timers.size, 0);
  });
  await settle();
  return {
    calls, html: () => renderToStaticMarkup(render()),
    poll: () => { for (const run of timers) run(); },
    click: async (label) => {
      const buttons = [...elements(render())].filter((el) => el.type === "button");
      const target = buttons.find((el) => el.props["aria-label"] === label);
      assert.ok(target, label);
      assert.ok(!target.props.disabled);
      target.props.onClick();
      await settle();
    },
  };
}

test("connects a bundled plugin, shows missing data, ignores late reads and switches it off", async (t) => {
  let resolvePoll, reads = 0;
  const ui = await fixture(t, (command, args) => {
    if (command === "plugin_catalog") {
      if (++reads === 1) return initial;
      return new Promise((resolve) => { resolvePoll = resolve; });
    }
    return { enabled: true, items: [
      clock, { ...fast, installed: true, enabled: args.enabled, status: args.enabled ? "missing" : "off" },
    ] };
  });
  assert.match(ui.html(), /UTC 17:05/);
  ui.poll();
  await ui.click("Подключить FastLLM");
  assert.deepEqual(ui.calls.at(-1), ["set_plugin_enabled", { id: "fastllm", enabled: true }]);
  resolvePoll(initial);
  await settle();
  assert.match(ui.html(), /Нет данных/);
  await ui.click("FastLLM");
  assert.deepEqual(ui.calls.at(-1), ["set_plugin_enabled", { id: "fastllm", enabled: false }]);
  assert.match(ui.html(), /Выключено/);
});

test("escapes JSON data, opens the local folder, saves the global switch and reports failures safely", async (t) => {
  let fails = false;
  const ui = await fixture(t, () => {
    if (fails) throw Error("sensitive path");
    return { enabled: true, items: [{ ...clock, kind: "local", value: "<b>OK</b>" }] };
  }, false);
  assert.match(ui.html(), /&lt;b&gt;OK&lt;\/b&gt;/);
  await ui.click("Open plugins folder");
  assert.ok(ui.calls.includes("open"));
  await ui.click("Show in menu bar");
  assert.ok(ui.calls.some((call) => call.menuBarPlugins === false));
  fails = true;
  await ui.click("UTC");
  assert.match(ui.html(), /role="alert"/);
  assert.doesNotMatch(ui.html(), /sensitive path/);
});

test("describes provider failures, built-in time zones, inactive entries and the menu bar limit", async (t) => {
  const statuses = ["sourceOff", "stale", "expired", "invalid", "paused", "overflow"];
  const items = statuses.map((status) => ({ ...clock, id: status + ".json", status, kind: "local" }));
  const ui = await fixture(t, () => ({ enabled: true, items: [
    ...items, { ...fast, installed: true, status: "expired" },
    ...["clock", "moscow", "tokyo"].map((id) => ({
      ...clock, id: id + ".json", status: "available", installed: false,
    })),
  ] }));
  const html = ui.html();
  assert.match(html, /build\.json/);
  assert.match(html, /&quot;version&quot;: 1/);
  assert.match(html, /&quot;utcOffsetMinutes&quot;: 330/);
  for (const text of ["Отключено в JSON", "Данные устарели", "Срок действия истёк", "Сеанс SSO истёк",
    "Проверьте файл JSON", "Показ в меню выключен", "Нет места в меню", "Всемирное время",
    "Подключить часы Москвы", "Подключить часы Токио", "UTC +03:00", "UTC +09:00"]) {
    assert.ok(html.includes(text), text);
  }
});

test("does not poll disabled plugins and resumes when the user explicitly enables the menu", async (t) => {
  let enabled = false;
  const ui = await fixture(t, () => ({ ...initial, enabled }));
  ui.poll();
  assert.equal(ui.calls.length, 1);
  enabled = true;
  await ui.click("Показывать в строке меню");
  assert.deepEqual(ui.calls[1], { menuBarPlugins: true });
  ui.poll();
  assert.equal(ui.calls.length, 4);
});
